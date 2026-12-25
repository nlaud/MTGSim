use crate::bot::{Bot, RandomBot};
use crate::bots::{HeuristicBot, SearchBot};
use clap::{Parser, ValueEnum};
use mtg_core::decision::{Decision, DecisionRequest, HandCardsPurpose, PriorityAction};
use mtg_core::object::{GroupId, TargetChoice};
use mtg_core::protocol::{ClientMessage, ServerMessage};
use mtg_core::qty::Qty;
use mtg_core::rng::Rng;
use std::io::{BufRead, Write};

pub const BUILTIN_BOTS: [&str; 3] = ["random", "heuristic", "search"];

pub fn builtin_bot(name: &str) -> Option<Box<dyn Bot>> {
    match name {
        "random" => Some(Box::new(RandomBot::new())),
        "heuristic" => Some(Box::new(HeuristicBot::new())),
        "search" => Some(Box::new(SearchBot::new())),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireAnswer {
    Decision(Box<Decision>),
    NoAnswer,
}

impl WireAnswer {
    fn decision(decision: Decision) -> Self {
        Self::Decision(Box::new(decision))
    }

    pub fn into_wire_decision(self) -> Decision {
        match self {
            Self::Decision(decision) => *decision,
            Self::NoAnswer => Decision::PassPriority,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DispatchOutcome {
    RanStdioBot,
    NotStdioBot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum WireBot {
    Random,
    Heuristic,
}

/// Arguments of the `stdio-bot` subcommand.
#[derive(Parser, Debug)]
#[command(name = "stdio-bot", hide = true)]
pub struct StdioBotArgs {
    #[arg(long, value_enum, default_value = "random")]
    pub bot: WireBot,
    #[arg(long, default_value_t = 1)]
    pub seed: u64,
}

pub fn run(args: &StdioBotArgs) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve(args, stdin.lock(), stdout.lock())
}

pub fn serve(
    args: &StdioBotArgs,
    input: impl BufRead,
    mut output: impl Write,
) -> std::io::Result<()> {
    let mut rng = Rng::seed_from_u64(args.seed);
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<ServerMessage>(&line) else {
            continue;
        };
        let ServerMessage::SeatView {
            view,
            decision_request: Some(request),
        } = message
        else {
            continue;
        };
        if request.seat() != Some(view.viewer_seat) {
            continue;
        }
        let decision = wire_decision(&request, args.bot, &mut rng).into_wire_decision();
        let reply = serde_json::to_string(&ClientMessage::Decision {
            decision,
            answers: Some(view.decision_index),
        })
        .map_err(std::io::Error::other)?;
        writeln!(output, "{reply}")?;
        output.flush()?;
    }
    Ok(())
}

fn cycle(cards: &[GroupId], count: usize) -> Vec<GroupId> {
    if cards.is_empty() {
        return Vec::new();
    }
    (0..count).map(|i| cards[i % cards.len()]).collect()
}

pub fn wire_decision(request: &DecisionRequest, bot: WireBot, rng: &mut Rng) -> WireAnswer {
    let answer = match request {
        DecisionRequest::Mulligan { .. } => Decision::Keep,
        DecisionRequest::OpeningHandActions { cards, .. } => Decision::OpeningHandAction {
            card_id: cards.first().copied(),
        },
        DecisionRequest::LondonMulliganBottom { count, cards, .. } => {
            Decision::LondonMulliganBottom {
                card_ids: cycle(cards, *count),
            }
        }
        DecisionRequest::DiscardToHandSize { count, cards, .. } => Decision::Discard {
            card_ids: cycle(cards, *count),
        },
        DecisionRequest::Priority { actions, .. } => {
            let usable: Vec<&PriorityAction> = actions
                .iter()
                .filter(|a| {
                    !matches!(
                        a,
                        PriorityAction::ActivateAbility {
                            is_mana_ability: true,
                            ..
                        }
                    )
                })
                .collect();
            let picked = match bot {
                WireBot::Heuristic => usable
                    .iter()
                    .find(|a| matches!(a, PriorityAction::PlayLand { .. }))
                    .or_else(|| {
                        usable
                            .iter()
                            .find(|a| matches!(a, PriorityAction::CastSpell { .. }))
                    })
                    .or_else(|| {
                        usable
                            .iter()
                            .find(|a| matches!(a, PriorityAction::TakeCompanion { .. }))
                    })
                    .copied(),
                WireBot::Random => {
                    let n = usable.len() as u64 + 1;
                    usable.get(rng.next_bounded(n) as usize).copied()
                }
            };
            match picked {
                Some(PriorityAction::PlayLand { group_id }) => Decision::PlayLand {
                    group_id: *group_id,
                },
                Some(PriorityAction::CastSpell { group_id }) => Decision::CastSpell {
                    group_id: *group_id,
                },
                Some(PriorityAction::TakeCompanion { group_id }) => Decision::TakeCompanion {
                    group_id: *group_id,
                },
                Some(PriorityAction::Special { group_id, action }) => Decision::Special {
                    group_id: *group_id,
                    special: *action,
                },
                Some(PriorityAction::ActivateAbility {
                    group_id,
                    ability_index,
                    qty,
                    ..
                }) => Decision::ActivateAbility {
                    group_id: *group_id,
                    ability_index: *ability_index,
                    qty: qty.clone(),
                    color_choices: None,
                },
                None => Decision::PassPriority,
            }
        }
        DecisionRequest::ChooseTargets {
            targets: specs,
            legal_choices,
            cancellable,
            ..
        } => {
            let targets: Vec<TargetChoice> = specs
                .iter()
                .zip(legal_choices)
                .filter_map(|(spec, choices)| {
                    let left_out = spec.up_to.then_some(TargetChoice::Skipped);
                    choices.first().copied().or(left_out)
                })
                .collect();
            if targets.len() == legal_choices.len() {
                Decision::ChooseTargets { targets }
            } else if *cancellable {
                Decision::CancelCast
            } else {
                return WireAnswer::NoAnswer;
            }
        }
        DecisionRequest::PayMana {
            can_auto_pay,
            cancellable,
            ..
        } => {
            if *can_auto_pay {
                Decision::PayMana { auto: true }
            } else if *cancellable {
                Decision::CancelCast
            } else {
                return WireAnswer::NoAnswer;
            }
        }
        DecisionRequest::ChooseColorChoice {
            options, amount, ..
        } => match options.first() {
            Some(color) => Decision::ChooseColorChoice {
                choices: vec![(*color, amount.clone())],
            },
            None => return WireAnswer::NoAnswer,
        },
        DecisionRequest::DeclareAttackers { .. } => Decision::DeclareAttackers {
            attacks: Vec::new(),
            bands: Vec::new(),
        },
        DecisionRequest::DeclareBlockers { .. } => Decision::DeclareBlockers { blocks: Vec::new() },
        DecisionRequest::OrderTriggers { groups, .. } => Decision::OrderTriggers {
            order: (0..groups.len()).collect(),
        },
        DecisionRequest::ChooseReplacement { .. } => {
            Decision::ChooseReplacement { option_index: 0 }
        }
        DecisionRequest::ChooseModes {
            min_modes,
            legal_modes,
            ..
        } => Decision::ChooseModes {
            modes: legal_modes
                .iter()
                .copied()
                .take(*min_modes.max(&1))
                .collect(),
        },
        DecisionRequest::ChooseX { min, .. } => Decision::ChooseX {
            x_value: min.clone(),
        },
        DecisionRequest::ChooseDivision { total, targets, .. } => Decision::ChooseDivision {
            parts: mtg_core::casting_division::even_division(*total, targets.len())
                .unwrap_or_default(),
        },
        DecisionRequest::ChooseOptional { .. } => Decision::ChooseOptional { accept: false },
        DecisionRequest::RevealDrawnCard { .. } => Decision::RevealDrawnCard { reveal: false },
        DecisionRequest::ChooseSticker { options, .. } => Decision::ChooseSticker {
            sticker: options.iter().find(|o| o.affordable).map(|o| o.sticker.id),
        },
        DecisionRequest::ChooseStickerTarget { candidates, .. } => match candidates.first() {
            Some(target) => Decision::ChooseStickerTarget { target: *target },
            None => return WireAnswer::NoAnswer,
        },
        DecisionRequest::ChooseStickerPosition { .. } => {
            Decision::ChooseStickerPosition { position: 0 }
        }
        DecisionRequest::ChooseFace { options, .. } => Decision::ChooseFace {
            choice_index: options
                .iter()
                .position(|option| !option.unaffordable)
                .unwrap_or(0),
        },
        DecisionRequest::ChooseOutsideGameCard { .. } => {
            Decision::ChooseOutsideGameCard { choice_index: 0 }
        }
        DecisionRequest::PayWard { .. } => Decision::PayWard { pay: false },
        DecisionRequest::PayUnless { .. } => Decision::PayUnless { pay: false },
        DecisionRequest::ChooseCopy {
            candidates,
            optional,
            ..
        } => Decision::ChooseCopy {
            choice: if *optional {
                None
            } else {
                candidates.first().copied()
            },
        },
        DecisionRequest::ChooseDamageSource { options, .. } => Decision::ChooseDamageSource {
            source: options.first().copied().unwrap_or(GroupId(0)),
        },
        DecisionRequest::ChooseNamed { .. } => request
            .named_choices()
            .into_iter()
            .next()
            .unwrap_or(Decision::ChooseNamed {
                choice: 0,
                name: None,
            }),
        DecisionRequest::ChooseGraveyardCards { .. } => Decision::ChooseGraveyardCards {
            choices: Vec::new(),
        },
        DecisionRequest::ChooseCommandZone { .. } => Decision::ChooseCommandZone { move_it: true },
        DecisionRequest::ChooseDungeon { options, .. } => match options.first() {
            Some(card_id) => Decision::ChooseDungeon {
                card_id: card_id.clone(),
            },
            None => return WireAnswer::NoAnswer,
        },
        DecisionRequest::ChooseRoom { options, .. } => match options.first() {
            Some(&room) => Decision::ChooseRoom { room },
            None => return WireAnswer::NoAnswer,
        },
        DecisionRequest::OrderLibraryCards { cards, .. } => Decision::OrderLibraryCards {
            order: cards.clone(),
        },
        DecisionRequest::ArrangeLibraryTop { cards, .. } => Decision::ArrangeLibraryTop {
            top: cards.iter().map(|c| c.group_id).collect(),
            other: Vec::new(),
        },
        DecisionRequest::ChooseLibraryCards { cards, max, .. } => Decision::ChooseLibraryCards {
            chosen: cards
                .iter()
                .filter(|c| c.selectable)
                .take(*max)
                .map(|c| c.group_id)
                .collect(),
        },
        DecisionRequest::ChooseHandCards {
            options,
            purpose: HandCardsPurpose::Amplify,
            ..
        } => Decision::ChooseHandCards {
            choices: options.clone(),
        },
        DecisionRequest::ChooseHandCards { options, min, .. } => Decision::ChooseHandCards {
            choices: options.iter().copied().take(*min as usize).collect(),
        },
        DecisionRequest::ChooseBehold { options, .. } => Decision::ChooseBehold {
            choice: options.first().copied(),
        },
        DecisionRequest::ChooseProliferate {
            permanent_options,
            player_options,
            ..
        } => Decision::ChooseProliferate {
            permanents: permanent_options.clone(),
            players: player_options.clone(),
        },
        DecisionRequest::ChoosePermanent { options, .. } => {
            Decision::ChoosePermanent { choice: options[0] }
        }
        DecisionRequest::ChooseExert { .. } => Decision::ChooseExert { chosen: Vec::new() },
        DecisionRequest::ChoosePlayer { options, .. } => Decision::ChoosePlayer {
            choice: options.first().copied().unwrap_or(0),
        },
        DecisionRequest::ChooseVote { .. } => Decision::ChooseVote { choice: Some(0) },
        DecisionRequest::ChooseEffectOption { .. } => Decision::ChooseEffectOption { choice: 0 },
        DecisionRequest::ChooseTimeTravel { .. } => Decision::ChooseTimeTravel {
            choices: Vec::new(),
        },
        DecisionRequest::ChooseOptionalCosts {
            options,
            may_decline,
            ..
        } => {
            let mut times = vec![0; options.len()];
            if !may_decline && let Some(must) = options.iter().position(|option| option.max > 0) {
                times[must] = 1;
            }
            Decision::ChooseOptionalCosts { times }
        }
        DecisionRequest::ChooseWaterbend { .. } => Decision::ChooseWaterbend {
            choices: Vec::new(),
        },
        DecisionRequest::ChooseAttachment { options, .. } => match options.first() {
            Some(target) => Decision::ChooseAttachment {
                target: Some(*target),
            },
            None => return WireAnswer::NoAnswer,
        },
        DecisionRequest::ChooseAttackTarget { options, .. } => match options.first() {
            Some(target) => Decision::ChooseAttackTarget { target: *target },
            None => return WireAnswer::NoAnswer,
        },
        DecisionRequest::ShortcutProposal { .. } => Decision::AcceptShortcut,
        DecisionRequest::SeparatePiles { cards, .. } => Decision::SeparatePiles {
            first_pile: (0..cards.len() / 2).collect(),
        },
        DecisionRequest::ChooseSector { creatures, .. } => Decision::ChooseSector {
            sectors: creatures
                .iter()
                .map(|(g, n)| (*g, vec![mtg_core::sectors::Sector::Alpha; *n]))
                .collect(),
        },
        DecisionRequest::ChooseParty { .. } => Decision::ChooseParty {
            creatures: Vec::new(),
        },
        DecisionRequest::ChoosePile { .. } => Decision::ChoosePile { pile: 0 },
        DecisionRequest::ChooseDoor { doors, .. } => Decision::ChooseDoor {
            door: doors.first().copied().unwrap_or(mtg_core::room::Door::Left),
        },
        DecisionRequest::CallCoinFlip { .. } => Decision::CallCoinFlip {
            side: mtg_ir::CoinSide::Heads,
        },
        DecisionRequest::ModifyDieRoll { .. } => Decision::ModifyDieRoll {
            option_index: None,
            die_index: 0,
        },
        DecisionRequest::IgnoreDieRoll { tied_indices, .. } => Decision::IgnoreDieRoll {
            die_index: tied_indices.first().copied().unwrap_or(0),
        },
        DecisionRequest::ChooseStoredDieRolls { .. } => Decision::ChooseStoredDieRolls {
            indices: Vec::new(),
        },
        DecisionRequest::ChooseLegend { options, .. } => match options.first() {
            Some(keep) => Decision::ChooseLegend { keep: *keep },
            None => return WireAnswer::NoAnswer,
        },
        DecisionRequest::ChooseSacrifice {
            up_to: true,
            materials_at_least,
            options,
            ..
        } => Decision::ChooseSacrifice {
            choices: crate::bot::first_of_the_piles(
                options,
                Qty::from(u64::from(materials_at_least.unwrap_or(0))),
            ),
        },
        DecisionRequest::ChooseSacrifice { options, count, .. } => {
            let want = count.to_usize().unwrap_or(1);
            Decision::ChooseSacrifice {
                choices: options
                    .iter()
                    .take(want)
                    .map(|(id, _)| (*id, Qty::from(1)))
                    .collect(),
            }
        }
        DecisionRequest::AssignCombatDamage { .. }
        | DecisionRequest::ChooseCrew { .. }
        | DecisionRequest::GameOver(_) => return WireAnswer::NoAnswer,
    };
    WireAnswer::decision(answer)
}

pub fn dispatch() -> DispatchOutcome {
    let mut args = std::env::args_os();
    if args.nth(1).is_none_or(|a| a != "stdio-bot") {
        return DispatchOutcome::NotStdioBot;
    }
    let parsed = StdioBotArgs::parse_from(std::iter::once("stdio-bot".into()).chain(args));
    if let Err(e) = run(&parsed) {
        eprintln!("stdio-bot: {e}");
        std::process::exit(1);
    }
    DispatchOutcome::RanStdioBot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unanswerable_requests_return_no_answer_distinct_from_priority_pass() {
        let mut rng = Rng::seed_from_u64(1);
        let priority = DecisionRequest::Priority {
            seat: 0,
            actions: Vec::new(),
            blocked: Vec::new(),
            blocked_abilities: Vec::new(),
        };
        assert_eq!(
            wire_decision(&priority, WireBot::Heuristic, &mut rng),
            WireAnswer::decision(Decision::PassPriority)
        );

        let crew = DecisionRequest::ChooseCrew {
            seat: 0,
            vehicle: GroupId(1),
            keyword: mtg_ir::KeywordId::Crew,
            power: 3,
            options: Vec::new(),
            cancellable: false,
        };
        let answer = wire_decision(&crew, WireBot::Heuristic, &mut rng);
        assert_eq!(answer, WireAnswer::NoAnswer);
        assert_eq!(answer.into_wire_decision(), Decision::PassPriority);
    }
}

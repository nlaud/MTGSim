//! The hidden `mtg-sim stdio-bot` subcommand and the built-in bot lookup by name.
//!
//! `stdio-bot` plays one seat over the stdio protocol (see `docs/bot-protocol.md`).
//! A stdio bot only sees a seat view and a decision request, so it has no game to search.
//! It answers from the request alone with a simple policy, and the engine replaces any answer it
//! refuses with a legal one, as it does for every outside bot.

use crate::bot::{Bot, RandomBot};
use crate::bots::{HeuristicBot, SearchBot};
use clap::{Parser, ValueEnum};
use mtg_core::decision::{Decision, DecisionRequest, PriorityAction};
use mtg_core::object::{GroupId, TargetChoice};
use mtg_core::protocol::{ClientMessage, ServerMessage};
use mtg_core::qty::Qty;
use mtg_core::rng::Rng;
use std::io::{BufRead, Write};

/// Names of the bots the server and the CLI can build without any outside process.
pub const BUILTIN_BOTS: [&str; 3] = ["random", "heuristic", "search"];

/// Builds a built-in bot by name.
pub fn builtin_bot(name: &str) -> Option<Box<dyn Bot>> {
    match name {
        "random" => Some(Box::new(RandomBot::new())),
        "heuristic" => Some(Box::new(HeuristicBot::new())),
        "search" => Some(Box::new(SearchBot::new())),
        _ => None,
    }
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

/// Runs the stdio bot on the process stdin and stdout until stdin closes.
pub fn run(args: &StdioBotArgs) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve(args, stdin.lock(), stdout.lock())
}

/// Plays one seat: reads one JSON message a line and answers each decision request.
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
        let decision = wire_decision(&request, args.bot, &mut rng);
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

/// A decision from the request alone.
/// Requests the policy cannot answer get a pass, which the engine refuses and replaces.
pub fn wire_decision(request: &DecisionRequest, bot: WireBot, rng: &mut Rng) -> Decision {
    match request {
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
            legal_choices,
            cancellable,
            ..
        } => {
            let targets: Vec<TargetChoice> = legal_choices
                .iter()
                .filter_map(|choices| choices.first().cloned())
                .collect();
            if targets.len() == legal_choices.len() {
                Decision::ChooseTargets { targets }
            } else if *cancellable {
                Decision::CancelCast
            } else {
                Decision::PassPriority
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
                Decision::PassPriority
            }
        }
        DecisionRequest::ChooseColorChoice {
            options, amount, ..
        } => match options.first() {
            Some(color) => Decision::ChooseColorChoice {
                choices: vec![(*color, amount.clone())],
            },
            None => Decision::PassPriority,
        },
        DecisionRequest::DeclareAttackers { .. } => Decision::DeclareAttackers {
            attacks: Vec::new(),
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
            sticker: options
                .iter()
                .find(|o| o.affordable)
                .map_or(0, |o| o.sticker.id),
        },
        DecisionRequest::ChooseStickerTarget { candidates, .. } => match candidates.first() {
            Some(target) => Decision::ChooseStickerTarget { target: *target },
            None => Decision::PassPriority,
        },
        DecisionRequest::ChooseStickerPosition { .. } => {
            Decision::ChooseStickerPosition { position: 0 }
        }
        DecisionRequest::ChooseFace { options, .. } => Decision::ChooseFace {
            choice_index: options.first().map_or(0, |o| o.face_index),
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
        DecisionRequest::ChooseNamed { .. } => Decision::ChooseNamed {
            choice: 0,
            name: None,
        },
        DecisionRequest::ChooseGraveyardCards { .. } => Decision::ChooseGraveyardCards {
            choices: Vec::new(),
        },
        DecisionRequest::ChooseCommandZone { .. } => Decision::ChooseCommandZone { move_it: true },
        DecisionRequest::ChooseDungeon { options, .. } => match options.first() {
            Some(card_id) => Decision::ChooseDungeon {
                card_id: card_id.clone(),
            },
            None => Decision::PassPriority,
        },
        DecisionRequest::ChooseRoom { options, .. } => match options.first() {
            Some(&room) => Decision::ChooseRoom { room },
            None => Decision::PassPriority,
        },
        DecisionRequest::OrderLibraryCards { cards, .. } => Decision::OrderLibraryCards {
            order: cards.clone(),
        },
        DecisionRequest::ChooseAttachment { options, .. } => match options.first() {
            Some(target) => Decision::ChooseAttachment {
                target: Some(*target),
            },
            None => Decision::PassPriority,
        },
        DecisionRequest::ChooseAttackTarget { options, .. } => match options.first() {
            Some(target) => Decision::ChooseAttackTarget { target: *target },
            None => Decision::PassPriority,
        },
        DecisionRequest::ShortcutProposal { .. } => Decision::AcceptShortcut,
        DecisionRequest::SeparatePiles { cards, .. } => Decision::SeparatePiles {
            first_pile: (0..cards.len() / 2).collect(),
        },
        DecisionRequest::ChooseSector { creatures, .. } => Decision::ChooseSector {
            sectors: creatures.iter().map(|(g, n)| (*g, vec![0; *n])).collect(),
        },
        DecisionRequest::ChooseParty { .. } => Decision::ChooseParty {
            creatures: Vec::new(),
        },
        DecisionRequest::ChoosePile { .. } => Decision::ChoosePile { pile: 0 },
        DecisionRequest::ChooseDoor { doors, .. } => Decision::ChooseDoor {
            door: doors.first().copied().unwrap_or(0),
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
            None => Decision::PassPriority,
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
        | DecisionRequest::GameOver(_) => Decision::PassPriority,
    }
}

/// Runs the hidden `stdio-bot` subcommand when it is the first argument.
/// Returns whether it ran, so `main` can skip its own parsing.
pub fn dispatch() -> bool {
    let mut args = std::env::args_os();
    if args.nth(1).is_none_or(|a| a != "stdio-bot") {
        return false;
    }
    let parsed = StdioBotArgs::parse_from(std::iter::once("stdio-bot".into()).chain(args));
    if let Err(e) = run(&parsed) {
        eprintln!("stdio-bot: {e}");
        std::process::exit(1);
    }
    true
}

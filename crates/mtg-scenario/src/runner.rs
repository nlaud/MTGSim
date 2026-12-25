use crate::parser::{CastMode, ScenarioCmd, TargetArg};
use crate::setup::{Script, check_effects};
use anyhow::{Result, anyhow};
use mtg_core::DecisionError;
use mtg_core::combat::{BlockerDamage, CopyDamage, DamageAssignment};
use mtg_core::decision::BlockAssignment;
use mtg_core::{
    CardDef, Decision, DecisionRequest, Game, GameStage, GroupId, ObjectKind, ObjectState,
    OptionalCost, Phase, PlayerId, PriorityAction, Qty, Step, TargetChoice,
};
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaColor;
use mtg_ir::obj_ref::CounterKind;
use std::collections::HashMap;

thread_local! {
    static REMEMBERED_TOP: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

pub fn run_scenario_commands(cmds: Vec<ScenarioCmd>) -> Result<()> {
    run_scenario_commands_with_cards(cmds, Vec::new())
}

pub fn run_scenario_commands_with_cards(
    cmds: Vec<ScenarioCmd>,
    extra_cards: Vec<(String, CardDef)>,
) -> Result<()> {
    let script = Script {
        cards: cmds
            .iter()
            .filter_map(|c| match c {
                ScenarioCmd::Card(card) => Some(card),
                _ => None,
            })
            .collect(),
        multifaces: cmds
            .iter()
            .filter(|c| matches!(c, ScenarioCmd::MultiFace { .. }))
            .collect(),
        interchangeable: cmds
            .iter()
            .filter_map(|c| match c {
                ScenarioCmd::Interchangeable { a, b } => Some((a.as_str(), b.as_str())),
                _ => None,
            })
            .collect(),
        steps: cmds.iter().collect(),
    };
    let mut game = script.build_game(extra_cards)?;
    for idx in 0..script.steps.len() {
        check_effects(&game)?;
        script.run_step(&mut game, idx)?;
    }
    check_effects(&game)
}

pub fn execute_step(game: &mut Game, cmd: &ScenarioCmd) -> Result<()> {
    match cmd.clone() {
        ScenarioCmd::Card(_)
        | ScenarioCmd::MultiFace { .. }
        | ScenarioCmd::Option { .. }
        | ScenarioCmd::ExpectFormatDeck { .. } => {}
        ScenarioCmd::Game(step) => crate::game_steps::execute_game_step(game, &step)?,
        ScenarioCmd::As { seat, cmd } => {
            if matches!(*cmd, ScenarioCmd::Pass) && game.pending_request.is_none() {
                let _ = game.advance();
            }
            let waiting = match (&*cmd, &game.pending_request) {
                (ScenarioCmd::Damage { .. }, _) => None,
                (
                    ScenarioCmd::Attack { .. }
                    | ScenarioCmd::AttackTargets { .. }
                    | ScenarioCmd::AttackBattle { .. }
                    | ScenarioCmd::Block { .. },
                    Some(DecisionRequest::Priority { .. }),
                ) => None,
                (_, request) => request.as_ref().and_then(|r| r.seat()),
            };
            if let Some(actual) = waiting
                && actual != seat - 1
            {
                return Err(anyhow!(
                    "The step is for seat {seat}, but seat {} decides now",
                    actual + 1
                ));
            }
            if matches!(*cmd, ScenarioCmd::Damage { .. }) {
                let (actual, _) = damage_request(game)?;
                if actual != seat - 1 {
                    return Err(anyhow!(
                        "Seat {} divides the damage now, not seat {seat}",
                        actual + 1
                    ));
                }
            }
            execute_step(game, &cmd)?;
        }
        ScenarioCmd::Concede { seat } => {
            let s = seat - 1;
            game.submit(Decision::Concede { seat: s }).map_err(|e| {
                anyhow::Error::new(e).context(format!("Failed to concede seat {seat}"))
            })?;
        }
        ScenarioCmd::ExpectPlayerLost { seat } => {
            let s = seat - 1;
            if !game.players.get(s).is_some_and(|p| p.lost) {
                return Err(anyhow!("Expected seat {seat} to have lost"));
            }
        }
        ScenarioCmd::SetDesignation(v) => {
            game.day_night = match v.as_str() {
                "day" => Some(mtg_core::day_night::DayNight::Day),
                "night" => Some(mtg_core::day_night::DayNight::Night),
                _ => None,
            };
        }
        ScenarioCmd::SetMonarch { seat } => {
            game.monarch = Some(seat - 1);
            game.bump_characteristics_generation();
        }
        ScenarioCmd::BotAnswers => {
            let mut rng = mtg_core::Rng::seed_from_u64(1);
            let decision = mtg_core::generate_legal_decision(game, &mut rng)
                .ok_or_else(|| anyhow!("A bot has no legal answer"))?;
            game.submit(decision)
                .map_err(|e| anyhow::Error::new(e).context("The answer of the bot was refused"))?;
            let _ = game.advance();
        }
        ScenarioCmd::SetInitiative { seat } => {
            game.initiative = Some(seat - 1);
            game.bump_characteristics_generation();
        }
        ScenarioCmd::SetRadCounters { seat, count } => {
            game.players[seat - 1]
                .counters
                .insert(CounterKind::Rad, Qty::from(i64::from(count)));
        }
        ScenarioCmd::Interchangeable { .. } => {}
        ScenarioCmd::SetSpeed { seat, speed } => {
            game.players[seat - 1].speed = Some(speed);
            game.bump_characteristics_generation();
            game.refresh_priority_request();
        }
        ScenarioCmd::SetLife { seat, life } => {
            let s = seat - 1;
            game.players[s].life = Qty::from(life);
        }
        ScenarioCmd::SetMana {
            seat,
            color,
            amount,
        } => {
            let s = seat - 1;
            let c = parse_mana_color(&color)?;
            game.players[s].mana_pool.add(c, &Qty::from(amount));
            game.refresh_priority_request();
        }
        ScenarioCmd::ZoneSetup { seat, zone, items } if zone == "stickers" => {
            let s = seat - 1;
            for item in items {
                let id = u32::try_from(game.players[s].sticker_sheet.len() + 1).unwrap_or(u32::MAX);
                let sticker = mtg_ir::sticker::StickerDef::parse(id, &item.name)
                    .ok_or_else(|| anyhow!("Unknown sticker '{}'", item.name))?;
                game.players[s].sticker_sheet.push(sticker);
            }
        }
        ScenarioCmd::ZoneSetup { seat, zone, items } => {
            let s = seat - 1;
            for item in items {
                let card_id = item.name.to_lowercase().replace(' ', "-");

                let mut state = ObjectState::new_card(&card_id, PlayerId(s));
                state.tapped = item.tapped;
                state.summoning_sick = item.sick;
                state.attraction_lights = item.lights.clone();
                if item.face_down {
                    state.face_down = true;
                    state.face_down_viewers = vec![PlayerId(s)];
                }
                if let Some(owner) = item.owner {
                    state.owner = PlayerId(owner - 1);
                    state.controller = PlayerId(s);
                }

                for counters in &item.counters {
                    let kind = counter_kind(&counters.kind)?;
                    state.counters.insert(kind, Qty::from(counters.count));
                }

                let gid = game.gen_group_id();
                match zone.as_str() {
                    "battlefield" => {
                        let from_command = game
                            .command
                            .groups
                            .iter()
                            .find(|g| {
                                g.state.commander.is_some()
                                    && g.state.owner == PlayerId(s)
                                    && matches!(&g.state.kind, mtg_core::ObjectKind::Card(c) if *c == card_id)
                            })
                            .map(|g| g.id);
                        if let Some(cid) = from_command {
                            let split_id = game.gen_group_id();
                            if let Some(group) = game.command.split_off(cid, &Qty::ONE, split_id) {
                                state.commander = group.state.commander;
                            }
                        }
                        if let Some(def) = game.catalog.peek(&card_id) {
                            if let Some(l) = def.face.loyalty {
                                state
                                    .counters
                                    .entry(CounterKind::Loyalty)
                                    .or_insert(Qty::from(l as i64));
                            }
                            if let Some(d) = def.face.defense {
                                state
                                    .counters
                                    .entry(CounterKind::Defense)
                                    .or_insert(Qty::from(d as i64));
                            }
                            if def
                                .face
                                .card_types
                                .contains(&mtg_ir::card_type::CardType::Battle)
                            {
                                state.protector = Some((s + 1) % game.players.len());
                            }
                            state.awaiting_attachment = def.face.enchant_filter.is_some();
                        }
                        game.battlefield.insert(
                            state,
                            Qty::from(item.qty),
                            mtg_core::PilePin::Unpinned,
                            gid,
                        );
                    }
                    "hand" => {
                        game.players[s].hand.insert(
                            state,
                            Qty::from(item.qty),
                            mtg_core::PilePin::Unpinned,
                            gid,
                        );
                    }
                    "graveyard" => {
                        game.players[s].graveyard.push_top(mtg_core::Group::new(
                            gid,
                            Qty::from(item.qty),
                            state,
                        ));
                    }
                    "library" => {
                        game.players[s].library.push_top(mtg_core::Group::new(
                            gid,
                            Qty::from(item.qty),
                            state,
                        ));
                    }
                    "exile" => {
                        game.exile.insert(
                            state,
                            Qty::from(item.qty),
                            mtg_core::PilePin::Unpinned,
                            gid,
                        );
                    }
                    "dungeons" => game.players[s].dungeons_outside.push(card_id.clone()),
                    "attractions" => {
                        for _ in 0..item.qty {
                            game.attraction_decks[s].push(state.clone());
                        }
                    }
                    "commander" | "deck" | "companion" => {}
                    "sideboard" => {
                        for _ in 0..item.qty {
                            game.players[s].sideboard.push(card_id.clone());
                        }
                    }
                    _ => return Err(anyhow!("Unknown zone for setup: '{zone}'")),
                }
            }
        }
        ScenarioCmd::CircleColors {
            seat,
            colors,
            items,
        } => {
            for item in items {
                let card_id = item.name.to_lowercase().replace(' ', "-");
                game.players[seat - 1]
                    .circled
                    .push((card_id, colors.clone()));
            }
        }
        ScenarioCmd::TurnSetup { turn, step, seat } => {
            let same_turn = game.turn_number == turn as u32;
            let new_turn = game.turn_number != turn as u32;
            game.turn_number = turn as u32;
            let (ph, st) = parse_step(&step)?;
            if game.step != st {
                for p in &mut game.players {
                    p.mana_pool.empty();
                }
            }
            game.phase = ph;
            game.step = st;
            game.active_player = ((turn as usize).saturating_sub(1)) % game.players.len();
            if new_turn {
                game.begin_player_control();
            }
            game.priority_player = Some(seat - 1);
            game.consecutive_passes = 0;
            game.pending_request = None;
            for g in &mut game.battlefield.groups {
                g.state.activations_this_turn.clear();
                g.state.loyalty_activated_this_turn = false;
                g.state.triggers_this_turn.clear();
            }
            if !same_turn {
                game.delayed_triggers.retain(|dt| !dt.until_end_of_turn);
                game.granted_triggers.retain(|gt| !gt.until_end_of_turn);
                let until_end = mtg_ir::continuous::EffectDuration::UntilEndOfTurn;
                game.continuous_effects.retain(|e| e.duration != until_end);
                game.replacement_effects.retain(|e| e.duration != until_end);
                game.bump_characteristics_generation();
            }
            game.check_step_triggers(st);
            let _ = game.advance();
        }
        ScenarioCmd::PlayLand { name } => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let seat = game.priority_player.unwrap_or(game.active_player);
            let gid = find_card_in_hand(game, seat, &name)
                .or_else(|| {
                    let playable = game.castable_outside_hand_ids(seat);
                    let named = game.exile.groups.iter().filter(|group| {
                        matches!(&group.state.kind, ObjectKind::Card(card)
                            if game.catalog.peek(card).is_some_and(|def| def_has_name(def, &name)))
                    });
                    named.map(|group| group.id).find(|id| playable.contains(id))
                })
                .or_else(|| find_card_in_graveyard(game, seat, &name))
                .ok_or_else(|| anyhow!("Land '{name}' not found in seat {} hand", seat + 1))?;
            game.submit(Decision::PlayLand { group_id: gid })
                .map_err(|e| {
                    anyhow::Error::new(e).context(format!("Failed to play land '{name}'"))
                })?;
            let _ = game.advance();
        }
        ScenarioCmd::Cast {
            name: card,
            mode,
            targets,
            sacrifice,
            auto_pay,
            modes,
            x,
        } => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let seat = game.priority_player.unwrap_or(game.active_player);
            let name = mode
                .as_ref()
                .map_or_else(|| card.clone(), |m| m.face_option_name(&card));
            let found: Vec<GroupId> = [
                find_card_in_hand(game, seat, &card),
                find_card_in_exile(game, seat, &card),
            ]
            .into_iter()
            .chain(cards_in_graveyard(game, seat, &card).map(Some))
            .chain([
                find_card_on_library_top(game, seat, &card),
                find_card_in_command_zone(game, seat, &card),
            ])
            .flatten()
            .collect();
            let gid = game
                .legal_priority_actions(seat)
                .into_iter()
                .find_map(|action| match action {
                    PriorityAction::CastSpell { group_id } if found.contains(&group_id) => {
                        Some(group_id)
                    }
                    _ => None,
                })
                .or_else(|| found.first().copied())
                .ok_or_else(|| {
                    anyhow!(
                        "Spell '{name}' not found in seat {} hand, exile, or graveyard",
                        seat + 1
                    )
                })?;

            game.submit(Decision::CastSpell { group_id: gid })
                .map_err(|e| {
                    anyhow::Error::new(e).context(format!("Failed to cast spell '{name}'"))
                })?;

            let pays_optional = matches!(
                mode,
                Some(
                    CastMode::Kicked
                        | CastMode::Buyback
                        | CastMode::Entwined
                        | CastMode::Offering
                        | CastMode::Paying(_)
                )
            );
            let mut asked_optional = false;
            let mut req = game.advance();
            let cast_res: Result<()> = (|| {
                loop {
                    match req {
                        DecisionRequest::ChooseFace { ref options, .. } => {
                            let chosen_idx = options
                                .iter()
                                .position(|opt| {
                                    let keyword =
                                        opt.keyword_cast.as_ref().map(|cast| cast.keyword);
                                    match mode {
                                        Some(CastMode::For(wanted)) => is_cast_for(wanted, keyword),
                                        _ => opt.name.eq_ignore_ascii_case(&name),
                                    }
                                })
                                .unwrap_or(0);
                            game.submit(Decision::ChooseFace {
                                choice_index: chosen_idx,
                            })
                            .map_err(|e| {
                                anyhow::Error::new(e)
                                    .context(format!("Failed to choose face for '{name}'"))
                            })?;
                            req = game.advance();
                        }
                        DecisionRequest::ChooseOptionalCosts {
                            ref options,
                            may_decline,
                            ..
                        } => {
                            asked_optional = true;
                            let forced = (!may_decline).then_some(CastMode::Kicked);
                            let times =
                                optional_cost_times(options, mode.as_ref().or(forced.as_ref()));
                            game.submit(Decision::ChooseOptionalCosts { times })
                                .map_err(|e| {
                                    anyhow::Error::new(e).context(format!(
                                        "Failed to choose optional costs for '{name}'"
                                    ))
                                })?;
                            req = game.advance();
                        }
                        DecisionRequest::ChooseModes { .. } => {
                            game.submit(Decision::ChooseModes {
                                modes: modes.clone(),
                            })
                            .map_err(|e| {
                                anyhow::Error::new(e)
                                    .context(format!("Failed to choose modes for '{name}'"))
                            })?;
                            req = game.advance();
                        }
                        DecisionRequest::ChooseX { .. } if x.is_none() => break,
                        DecisionRequest::ChooseX { .. } => {
                            let x_value = x.unwrap_or_default();
                            game.submit(Decision::ChooseX {
                                x_value: Qty::from(x_value),
                            })
                            .map_err(|e| {
                                anyhow::Error::new(e)
                                    .context(format!("Failed to choose X for '{name}'"))
                            })?;
                            req = game.advance();
                        }
                        DecisionRequest::ChooseTargets { .. } if targets.is_empty() => break,
                        DecisionRequest::ChooseTargets { .. } => {
                            let chosen = targets
                                .iter()
                                .map(|t| resolve_target_arg(game, t))
                                .collect::<Result<Vec<_>>>()?;
                            let chosen = targets_in_their_slots(game, chosen);
                            game.submit(Decision::ChooseTargets { targets: chosen })
                                .map_err(|e| {
                                    anyhow::Error::new(e)
                                        .context(format!("Failed to choose targets for '{name}'"))
                                })?;
                            req = game.advance();
                        }
                        DecisionRequest::ChooseSacrifice { count, .. } => {
                            if let Some(ref sac_name) = sacrifice {
                                let sac_gid = find_card_on_battlefield(game, seat, sac_name)
                                    .ok_or_else(|| {
                                        anyhow!(
                                            "Sacrifice target '{sac_name}' not found on seat {} battlefield",
                                            seat + 1
                                        )
                                    })?;
                                game.submit(Decision::ChooseSacrifice {
                                    choices: vec![(sac_gid, count)],
                                })
                                .map_err(|e| {
                                    anyhow::Error::new(e)
                                        .context(format!("Failed to choose sacrifice for '{name}'"))
                                })?;
                                req = game.advance();
                            } else {
                                break;
                            }
                        }
                        DecisionRequest::PayMana { .. } if auto_pay => {
                            game.submit(Decision::PayMana { auto: true }).map_err(|e| {
                                anyhow::Error::new(e)
                                    .context(format!("Failed to auto-pay mana for '{name}'"))
                            })?;
                            break;
                        }
                        _ => break,
                    }
                }
                if pays_optional && !asked_optional {
                    return Err(anyhow!("No optional cost of '{name}' can be paid"));
                }
                if let Some(CastMode::For(wanted)) = mode
                    && !is_cast_for(wanted, keyword_of_last_cast(game))
                {
                    return Err(anyhow!("'{name}' is not offered"));
                }
                Ok(())
            })();
            if let Err(err) = cast_res {
                if err.downcast_ref::<DecisionError>().is_some()
                    && game.submit(Decision::CancelCast).is_ok()
                {
                    let _ = game.advance();
                }
                return Err(err);
            }
        }
        ScenarioCmd::Activate {
            seat,
            name,
            qty,
            ability_index,
            loyalty,
            targets,
            color,
            colors,
            sacrifice,
        } => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let s = seat - 1;
            let copies = [
                find_card_on_battlefield(game, s, &name),
                find_card_in_graveyard(game, s, &name),
                find_card_in_hand(game, s, &name),
                find_card_in_command_zone(game, s, &name),
            ];
            let gid = copies
                .into_iter()
                .flatten()
                .find(|id| is_offered_activation(game, *id))
                .or_else(|| copies.into_iter().flatten().next())
                .ok_or_else(|| {
                    anyhow!("Permanent '{name}' not found on seat {seat} battlefield")
                })?;

            let def = game
                .battlefield
                .find(gid)
                .or_else(|| game.players[s].graveyard.find(gid))
                .or_else(|| game.command.find(gid))
                .or_else(|| game.players[s].hand.find(gid))
                .and_then(|g| game.get_card_def(&g.state.kind))
                .ok_or_else(|| anyhow!("Card def for '{name}' not found"))?;

            let act_idx = if let Some(idx) = ability_index {
                idx
            } else if let Some(l_cost) = loyalty {
                def.face
                    .abilities
                    .iter()
                    .position(|ab| match ab {
                        mtg_ir::Ability::Activated { costs, .. } => costs
                            .iter()
                            .any(|c| matches!(c, mtg_ir::Cost::Loyalty(v) if *v == l_cost)),
                        _ => false,
                    })
                    .ok_or_else(|| {
                        anyhow!("No ability with loyalty cost {l_cost} found on '{name}'")
                    })?
            } else {
                def.face
                    .abilities
                    .iter()
                    .position(|ab| matches!(ab, mtg_ir::Ability::Activated { .. }))
                    .unwrap_or(0)
            };

            let act_qty = Qty::from(qty.unwrap_or(1));
            let mut color_choices = None;
            if let Some(c_str) = color {
                let c = parse_mana_color(&c_str)?;
                color_choices = Some(vec![(c, act_qty.clone())]);
            } else if !colors.is_empty() {
                let mut list = Vec::new();
                for (c_str, count) in colors {
                    let c = parse_mana_color(&c_str)?;
                    list.push((c, Qty::from(count)));
                }
                color_choices = Some(list);
            }

            game.submit(Decision::ActivateAbility {
                group_id: gid,
                ability_index: act_idx,
                qty: act_qty,
                color_choices,
            })
            .map_err(|e| {
                anyhow::Error::new(e).context(format!("Failed to activate ability on '{name}'"))
            })?;

            if let Some(DecisionRequest::ChooseCrew {
                keyword,
                power,
                options,
                ..
            }) = game.pending_request.clone()
            {
                let choices = mtg_core::keywords::crew::fewest_to_tap(keyword, power, &options)
                    .ok_or_else(|| anyhow!("Not enough power to tap for '{name}'"))?;
                game.submit(Decision::ChooseCrew { choices }).map_err(|e| {
                    anyhow::Error::new(e).context(format!("Failed to choose a crew for '{name}'"))
                })?;
            }

            if let Some(DecisionRequest::ChooseSacrifice {
                count,
                materials_at_least: None,
                ..
            }) = game.pending_request.clone()
            {
                let sac_name = sacrifice
                    .as_ref()
                    .ok_or_else(|| anyhow!("'{name}' asks what to sacrifice"))?;
                let sac_gid = find_card_on_battlefield(game, s, sac_name).ok_or_else(|| {
                    anyhow!("Sacrifice target '{sac_name}' not found on seat {seat}")
                })?;
                game.submit(Decision::ChooseSacrifice {
                    choices: vec![(sac_gid, count)],
                })
                .map_err(|e| {
                    anyhow::Error::new(e)
                        .context(format!("Failed to choose sacrifice for '{name}'"))
                })?;
            }

            if targets.is_empty()
                && matches!(
                    game.pending_request,
                    Some(DecisionRequest::ChooseTargets { .. })
                )
            {
                return Ok(());
            }
            if let Some(DecisionRequest::ChooseTargets { .. }) = &game.pending_request {
                let chosen_targets = targets
                    .iter()
                    .map(|t| resolve_target_arg(game, t))
                    .collect::<Result<Vec<_>>>()?;
                let chosen_targets = targets_in_their_slots(game, chosen_targets);
                game.submit(Decision::ChooseTargets {
                    targets: chosen_targets,
                })
                .map_err(|e| {
                    anyhow::Error::new(e)
                        .context(format!("Failed to choose targets for ability on '{name}'"))
                })?;
            }

            if let Some(DecisionRequest::PayMana {
                can_auto_pay: true, ..
            }) = &game.pending_request
                && game
                    .pending_cast
                    .as_ref()
                    .and_then(|p| p.activation.as_ref())
                    .is_some()
            {
                game.submit(Decision::PayMana { auto: true }).map_err(|e| {
                    anyhow::Error::new(e)
                        .context(format!("Failed to pay mana for ability on '{name}'"))
                })?;
            }
        }
        ScenarioCmd::AttackBattle {
            attacker,
            battle,
            refused,
        } => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let seat = game.active_player;
            let gid = find_card_on_battlefield(game, seat, &attacker)
                .ok_or_else(|| anyhow!("Attacker '{attacker}' not found"))?;
            let battle_gid = (0..game.players.len())
                .find_map(|s| find_card_on_battlefield(game, s, &battle))
                .ok_or_else(|| anyhow!("Battle '{battle}' not found"))?;
            let attacks = vec![(
                gid,
                Qty::from(1),
                mtg_core::AttackTarget::Battle(battle_gid),
            )];
            match (
                refused,
                game.submit(Decision::DeclareAttackers {
                    attacks,
                    bands: Vec::new(),
                }),
            ) {
                (false, Err(e)) => return Err(anyhow!("Failed to declare attackers: {e}")),
                (true, Ok(())) => {
                    return Err(anyhow!(
                        "The attack on '{battle}' was accepted, expected a refusal"
                    ));
                }
                _ => {}
            }
        }
        ScenarioCmd::AttackTargets {
            bands,
            attacks: wanted,
            refused,
        } => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let seat = game.active_player;
            let mut attacks = Vec::with_capacity(wanted.len());
            for (name, qty, target) in &wanted {
                let gid = find_card_on_battlefield(game, seat, name).ok_or_else(|| {
                    anyhow!(
                        "Attacker '{name}' not found on seat {} battlefield",
                        seat + 1
                    )
                })?;
                let resolved_target = match target {
                    crate::parser::ScenarioAttackTarget::Seat(s) => {
                        mtg_core::AttackTarget::Player(s - 1)
                    }
                    crate::parser::ScenarioAttackTarget::Planeswalker(pw) => {
                        let pw_gid = (0..game.players.len())
                            .find_map(|s| find_card_on_battlefield(game, s, pw))
                            .ok_or_else(|| anyhow!("Planeswalker '{pw}' not found"))?;
                        mtg_core::AttackTarget::Planeswalker(pw_gid)
                    }
                    crate::parser::ScenarioAttackTarget::Battle(b) => {
                        let b_gid = (0..game.players.len())
                            .find_map(|s| find_card_on_battlefield(game, s, b))
                            .ok_or_else(|| anyhow!("Battle '{b}' not found"))?;
                        mtg_core::AttackTarget::Battle(b_gid)
                    }
                };
                attacks.push((gid, Qty::from(*qty), resolved_target));
            }
            match (
                refused,
                game.submit(Decision::DeclareAttackers { attacks, bands }),
            ) {
                (false, Err(e)) => return Err(anyhow!("Failed to declare attackers: {e}")),
                (true, Ok(())) => {
                    return Err(anyhow!(
                        "Attacks {wanted:?} were accepted, expected a refusal"
                    ));
                }
                _ => {}
            }
        }
        ScenarioCmd::Attack {
            bands,
            attacks: wanted,
            refused,
        } => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let seat = game.active_player;
            let mut attacks = Vec::with_capacity(wanted.len());
            for crate::parser::ScenarioAttack {
                attacker: name,
                qty,
                defender_seat,
                attacked_permanent,
            } in &wanted
            {
                let gid = find_card_on_battlefield(game, seat, name).ok_or_else(|| {
                    anyhow!(
                        "Attacker '{name}' not found on seat {} battlefield",
                        seat + 1
                    )
                })?;
                let target = match attacked_permanent {
                    None => mtg_core::AttackTarget::Player(defender_seat - 1),
                    Some(object) => {
                        let object_gid = find_card_on_battlefield(game, defender_seat - 1, object)
                            .or_else(|| {
                                (0..game.players.len())
                                    .find_map(|s| find_card_on_battlefield(game, s, object))
                            })
                            .ok_or_else(|| {
                                anyhow!("Defender '{object}' not found on seat {defender_seat}")
                            })?;
                        let is_battle = game.battlefield.find(object_gid).is_some_and(|g| {
                            game.compute_characteristics(g)
                                .card_types
                                .contains(&mtg_ir::card_type::CardType::Battle)
                        });
                        if is_battle {
                            mtg_core::AttackTarget::Battle(object_gid)
                        } else {
                            mtg_core::AttackTarget::Planeswalker(object_gid)
                        }
                    }
                };
                attacks.push((gid, Qty::from(*qty), target));
            }
            match (
                refused,
                game.submit(Decision::DeclareAttackers { attacks, bands }),
            ) {
                (false, Err(e)) => return Err(anyhow!("Failed to declare attackers: {e}")),
                (true, Ok(())) => {
                    return Err(anyhow!(
                        "Attacks {wanted:?} were accepted, expected a refusal"
                    ));
                }
                _ => {}
            }
        }
        ScenarioCmd::Block {
            blocks: wanted,
            refused,
        } => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let defender_seat = match &game.pending_request {
                Some(DecisionRequest::DeclareBlockers { seat, .. }) => *seat,
                _ => game.next_alive(game.active_player),
            };
            let mut blocks = Vec::with_capacity(wanted.len());
            for want in &wanted {
                let blocker = &want.blocker;
                let attacker = &want.attacker;
                let b_gid =
                    find_card_on_battlefield(game, defender_seat, blocker).ok_or_else(|| {
                        anyhow!(
                            "Blocker '{blocker}' not found on seat {} battlefield",
                            defender_seat + 1
                        )
                    })?;
                let named = |att: &&mtg_core::AttackDeclaration| {
                    game.battlefield
                        .find(att.attacker_group)
                        .is_some_and(|g| match &g.state.kind {
                            ObjectKind::Card(cid) => {
                                game.catalog
                                    .peek(cid)
                                    .is_some_and(|def| def.face.name.eq_ignore_ascii_case(attacker))
                                    || cid.eq_ignore_ascii_case(attacker)
                            }
                            ObjectKind::Token(t) => t.name.eq_ignore_ascii_case(attacker),
                            ObjectKind::Ability(_) => false,
                        })
                };
                let a_gid = game
                    .attacks
                    .iter()
                    .filter(named)
                    .find(|att| att.defender_seat == defender_seat)
                    .or_else(|| game.attacks.iter().find(named))
                    .map(|att| att.attacker_group)
                    .ok_or_else(|| {
                        anyhow!("Attacker '{attacker}' not found among attacking groups")
                    })?;
                let attackers = match (want.with, want.each) {
                    (Some(k), _) => wanted
                        .get(k)
                        .and_then(|_| blocks.get(k))
                        .map_or(Qty::ONE, |b: &BlockAssignment| b.attackers.clone()),
                    (None, Some(each)) => Qty::from((want.qty / each.max(1)).max(1)),
                    (None, None) => {
                        let pile = game
                            .battlefield
                            .find(a_gid)
                            .map_or(Qty::ONE, |g| g.qty.clone());
                        Qty::from(want.qty).min(pile)
                    }
                };
                blocks.push(BlockAssignment {
                    blocker: b_gid,
                    blockers: Qty::from(want.qty),
                    attacker: a_gid,
                    attackers,
                    with_block: want.with.map(|k| u32::try_from(k).unwrap_or(u32::MAX)),
                });
            }
            let result = game.submit(Decision::DeclareBlockers { blocks });
            match (refused, result) {
                (false, Err(e)) => return Err(anyhow!("Failed to declare blockers: {e}")),
                (true, Ok(())) => {
                    return Err(anyhow!(
                        "Blocks {wanted:?} were accepted, expected a refusal"
                    ));
                }
                _ => {}
            }
        }
        ScenarioCmd::Damage { divisions, refused } => {
            let (_, choices) = damage_request(game)?;
            let mut assignments: Vec<DamageAssignment> =
                choices.iter().map(|c| c.suggested.clone()).collect();
            let mut divided = vec![false; choices.len()];
            for division in &divisions {
                let found = choices.iter().zip(&divided).position(|(c, done)| {
                    !done
                        && group_name(game, c.attacker)
                            .is_some_and(|n| n.eq_ignore_ascii_case(&division.attacker))
                        && division.blockers.iter().all(|wanted| {
                            c.blockers.iter().any(|b| {
                                group_name(game, b.blocker)
                                    .is_some_and(|n| n.eq_ignore_ascii_case(&wanted.blocker))
                            })
                        })
                });
                let i = found.ok_or_else(|| {
                    anyhow!("No attacker '{}' with those blockers", division.attacker)
                })?;
                divided[i] = true;
                let choice = &choices[i];
                let mut copies: HashMap<String, Vec<CopyDamage>> = HashMap::new();
                let blockers = choice
                    .blockers
                    .iter()
                    .map(|share| {
                        let named = division.blockers.iter().find(|wanted| {
                            group_name(game, share.blocker)
                                .is_some_and(|n| n.eq_ignore_ascii_case(&wanted.blocker))
                        });
                        let split = match named {
                            Some(wanted) => take_copies(
                                copies
                                    .entry(wanted.blocker.to_lowercase())
                                    .or_insert_with(|| {
                                        wanted
                                            .split
                                            .iter()
                                            .map(|part| CopyDamage {
                                                copies: Qty::from(part.copies),
                                                each: part.each,
                                            })
                                            .collect()
                                    }),
                                choice
                                    .blockers
                                    .iter()
                                    .filter(|other| {
                                        group_name(game, other.blocker).is_some_and(|n| {
                                            n.eq_ignore_ascii_case(&wanted.blocker)
                                        })
                                    })
                                    .count(),
                                &share.copies,
                            ),
                            None => vec![CopyDamage {
                                copies: share.copies.clone(),
                                each: 0,
                            }],
                        };
                        BlockerDamage {
                            blocker: share.blocker,
                            split,
                        }
                    })
                    .collect();
                assignments[i] = DamageAssignment {
                    attacker: choice.attacker,
                    blockers,
                    player: division.player,
                };
            }
            let result = game.submit(Decision::AssignCombatDamage { assignments });
            match (refused, result) {
                (false, Err(e)) => return Err(anyhow!("Failed to divide damage: {e}")),
                (true, Ok(())) => {
                    return Err(anyhow!(
                        "Damage division {divisions:?} was accepted, expected a refusal"
                    ));
                }
                _ => {}
            }
        }
        ScenarioCmd::Record { start } => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let decision = if start {
                Decision::StartRecording
            } else {
                Decision::StopRecording
            };
            game.submit(decision)
                .map_err(|e| anyhow::Error::new(e).context("Failed to change the recording"))?;
        }
        ScenarioCmd::Repeat(times) => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            game.submit(Decision::RepeatRecorded { times })
                .map_err(|e| anyhow::Error::new(e).context("Failed to repeat the recording"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectDraw => match &game.stage {
            GameStage::Over(go) if go.winner.is_none() => {}
            other => {
                return Err(anyhow!(
                    "Expected the game to be a draw, but it is {other:?}"
                ));
            }
        },
        ScenarioCmd::SpecialAction { seat, name } => {
            let s = seat - 1;
            let gid = find_card_in_hand(game, s, &name)
                .or_else(|| find_card_on_battlefield(game, s, &name))
                .or_else(|| {
                    (0..game.players.len()).find_map(|p| find_card_on_battlefield(game, p, &name))
                })
                .ok_or_else(|| anyhow!("'{name}' not found for a special action"))?;
            let Some(DecisionRequest::Priority { actions, .. }) = &game.pending_request else {
                return Err(anyhow!("No priority for a special action"));
            };
            let special = actions
                .iter()
                .find_map(|a| match a {
                    PriorityAction::Special { group_id, action } if *group_id == gid => {
                        Some(*action)
                    }
                    _ => None,
                })
                .ok_or_else(|| anyhow!("'{name}' offers no special action now"))?;
            game.submit(Decision::Special {
                group_id: gid,
                special,
            })
            .map_err(|e| anyhow::Error::new(e).context("Special action failed"))?;
        }
        ScenarioCmd::CancelCast => {
            game.submit(Decision::CancelCast)
                .map_err(|e| anyhow::Error::new(e).context("Failed to cancel the cast"))?;
        }
        ScenarioCmd::AutoPay => {
            if let Some(DecisionRequest::PayMana { .. }) = game.pending_request {
                game.submit(Decision::PayMana { auto: true })
                    .map_err(|e| anyhow::Error::new(e).context("Failed to auto-pay"))?;
            }
        }
        ScenarioCmd::PayByHand => {
            if !matches!(game.pending_request, Some(DecisionRequest::PayMana { .. })) {
                return Err(anyhow!("No cost is waiting to be paid"));
            }
            while matches!(game.pending_request, Some(DecisionRequest::PayMana { .. })) {
                let step = game
                    .next_mana_decision()
                    .ok_or_else(|| anyhow!("No mana ability helps to pay the cost"))?;
                game.submit(step)
                    .map_err(|e| anyhow::Error::new(e).context("Failed to activate for mana"))?;
            }
        }
        ScenarioCmd::OrderTriggers(order) => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            game.submit(Decision::OrderTriggers {
                order: order.clone(),
            })
            .map_err(|e| anyhow::Error::new(e).context("Failed to order triggers"))?;
        }
        ScenarioCmd::Pass => {
            if game.pending_request.is_none() {
                let req = game.advance();
                if let DecisionRequest::OrderTriggers { groups, .. } = req {
                    game.submit(Decision::OrderTriggers {
                        order: (0..groups.len()).collect(),
                    })
                    .map_err(|e| anyhow::Error::new(e).context("Failed to order triggers"))?;
                    let _ = game.advance();
                }
            }
            if let Some(DecisionRequest::OrderTriggers { groups, .. }) = &game.pending_request {
                let order = (0..groups.len()).collect();
                game.submit(Decision::OrderTriggers { order })
                    .map_err(|e| anyhow::Error::new(e).context("Failed to order triggers"))?;
            } else {
                game.submit(Decision::PassPriority)
                    .map_err(|e| anyhow::Error::new(e).context("Failed to pass priority"))?;
            }
            let _ = game.advance();
        }
        ScenarioCmd::ChooseTargets(targets) => {
            let mut chosen = Vec::new();
            for t in &targets {
                match t {
                    TargetArg::Object {
                        seat: t_seat,
                        name: t_name,
                    } => {
                        let t_gid = find_target_object(game, t_seat - 1, t_name)
                                .ok_or_else(|| anyhow!("Target object '{t_name}' not found on seat {} battlefield or stack", t_seat))?;
                        chosen.push(TargetChoice::Object(t_gid));
                    }
                    TargetArg::Player(p_seat) => {
                        chosen.push(TargetChoice::Player(PlayerId(p_seat - 1)));
                    }
                }
            }
            let chosen = targets_in_their_slots(game, chosen);
            game.submit(Decision::ChooseTargets { targets: chosen })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose targets"))?;
        }
        ScenarioCmd::ExpectRefusedTargets(targets) => {
            let chosen = targets
                .iter()
                .map(|t| resolve_target_arg(game, t))
                .collect::<Result<Vec<_>>>()?;
            let before = game.pending_request.clone();
            if game
                .submit(Decision::ChooseTargets { targets: chosen })
                .is_ok()
            {
                return Err(anyhow!("The engine accepted targets it should refuse"));
            }
            if game.pending_request != before {
                return Err(anyhow!("A refused choice of targets changed the question"));
            }
        }
        ScenarioCmd::ExpectRefusedColor(color) => {
            let c = parse_mana_color(&color)?;
            let before = game.pending_request.clone();
            if game
                .submit(Decision::ChooseColorChoice {
                    choices: vec![(c, Qty::ONE)],
                })
                .is_ok()
            {
                return Err(anyhow!("The engine accepted a color it should refuse"));
            }
            if game.pending_request != before {
                return Err(anyhow!("A refused color changed the question"));
            }
        }
        ScenarioCmd::ExpectRefusedX(x_value) => {
            let before = game.pending_request.clone();
            if game
                .submit(Decision::ChooseX {
                    x_value: Qty::from(x_value),
                })
                .is_ok()
            {
                return Err(anyhow!(
                    "The engine accepted X = {x_value}, which it should refuse"
                ));
            }
            if game.pending_request != before {
                return Err(anyhow!("A refused X choice changed the question"));
            }
        }
        ScenarioCmd::ExpectQuestionText { source, text } => {
            let Some((source_name, shown)) =
                game.pending_request.as_ref().and_then(|r| r.asker_text())
            else {
                return Err(anyhow!("No question that shows a rules text is pending"));
            };
            let shown = shown.replace('\n', " | ");
            if source_name != source || shown != *text {
                return Err(anyhow!(
                    "The question shows {source_name:?}: {shown:?}, expected {source:?}: {text:?}"
                ));
            }
        }
        ScenarioCmd::ExpectAbilityText { name, text } => {
            let shown: Vec<String> = game
                .ability_texts()
                .into_iter()
                .filter(|entry| game.group_name(entry.group_id) == *name)
                .map(|entry| entry.text)
                .collect();
            if !shown.contains(&text) {
                return Err(anyhow!(
                    "The abilities of {name:?} show {shown:?}, expected {text:?}"
                ));
            }
        }
        ScenarioCmd::ExpectColorsShown { name, colors } => {
            let shown: Vec<_> = game
                .full_view()
                .battlefield_characteristics
                .into_iter()
                .filter(|entry| game.group_name(entry.group_id) == *name)
                .map(|entry| entry.chosen_colors)
                .collect();
            if !shown.contains(&colors) {
                return Err(anyhow!(
                    "The table shows the colors {shown:?} on {name:?}, expected {colors:?}"
                ));
            }
        }
        ScenarioCmd::ExpectStackText { source, text } => {
            let shown: Vec<(String, String)> = game
                .full_view()
                .stack_texts
                .into_iter()
                .map(|entry| (entry.source_name, entry.text.replace('\n', " | ")))
                .collect();
            if !shown
                .iter()
                .any(|(name, said)| *name == source && *said == text)
            {
                return Err(anyhow!(
                    "The stack shows {shown:?}, expected {source:?}: {text:?}"
                ));
            }
        }
        ScenarioCmd::ExpectLegalTargets { slot, targets } => {
            let Some(DecisionRequest::ChooseTargets { legal_choices, .. }) =
                game.pending_request.clone()
            else {
                return Err(anyhow!("No question about targets is pending"));
            };
            let offered = legal_choices
                .get(slot - 1)
                .ok_or_else(|| anyhow!("The question has no target slot {slot}"))?;
            let mut expected = targets
                .iter()
                .map(|t| resolve_target_arg(game, t))
                .collect::<Result<Vec<_>>>()?;
            let mut offered = offered.clone();
            expected.sort_by_key(|t| format!("{t:?}"));
            offered.sort_by_key(|t| format!("{t:?}"));
            if offered != expected {
                return Err(anyhow!(
                    "Slot {slot} offers {offered:?}, expected {expected:?}"
                ));
            }
        }
        ScenarioCmd::ExpectSeenHand {
            viewer,
            owner,
            hidden,
            names,
        } => {
            let view = game.seat_view(viewer - 1);
            let player = &view.players[owner - 1];
            match (hidden, &player.hand) {
                (Some(n), None) if player.hand_count == Qty::from(n) => {}
                (Some(n), seen) => {
                    return Err(anyhow!(
                        "Seat {viewer} should see {n} hidden cards of seat {owner}, saw {seen:?} and a count of {:?}",
                        player.hand_count
                    ));
                }
                (None, Some(cards)) => {
                    let mut seen: Vec<String> = cards
                        .iter()
                        .flat_map(|g| {
                            let name = match &g.state.kind {
                                Some(ObjectKind::Card(id)) => game.card_name(id),
                                Some(_) => game.group_name(g.id),
                                None => "a face-down card".to_string(),
                            };
                            let times = g.qty.to_usize().unwrap_or(1);
                            std::iter::repeat_n(name, times)
                        })
                        .collect();
                    let mut wanted = names.clone();
                    seen.sort();
                    wanted.sort();
                    if seen != wanted {
                        return Err(anyhow!("Seat {viewer} sees {seen:?}, expected {wanted:?}"));
                    }
                }
                (None, None) => {
                    return Err(anyhow!("Seat {viewer} cannot see the hand of seat {owner}"));
                }
            }
        }
        ScenarioCmd::ExpectSeenExile { viewer, names } => {
            let view = game.seat_view(viewer - 1);
            let mut seen: Vec<String> = view
                .exile
                .iter()
                .flat_map(|g| {
                    let name = match &g.state.kind {
                        Some(ObjectKind::Card(id)) => game.card_name(id),
                        Some(_) => game.group_name(g.id),
                        None => "a face-down card".to_string(),
                    };
                    std::iter::repeat_n(name, g.qty.to_usize().unwrap_or(1))
                })
                .collect();
            let mut wanted = names.clone();
            seen.sort();
            wanted.sort();
            if seen != wanted {
                return Err(anyhow!(
                    "Seat {viewer} sees the exile zone as {seen:?}, expected {wanted:?}"
                ));
            }
        }
        ScenarioCmd::ExpectSeenLibrary {
            viewer,
            owner,
            count,
        } => {
            let view = game.seat_view(viewer - 1);
            if view.players[owner - 1].library_count != Qty::from(count) {
                return Err(anyhow!(
                    "Seat {viewer} sees a library of {:?} cards, expected {count}",
                    view.players[owner - 1].library_count
                ));
            }
        }
        ScenarioCmd::OrderLibrary(names) => {
            let Some(DecisionRequest::OrderLibraryCards { seat, cards, .. }) =
                game.pending_request.clone()
            else {
                return Err(anyhow!("No library arrangement is pending"));
            };
            let mut order = Vec::new();
            for name in &names {
                let gid = cards
                    .iter()
                    .copied()
                    .find(|id| {
                        game.players[seat].library.find(*id).is_some_and(|g| {
                            matches!(&g.state.kind, ObjectKind::Card(cid)
                                if game.catalog.peek(cid).is_some_and(|d| def_has_name(d, name)))
                        })
                    })
                    .ok_or_else(|| anyhow!("Card '{name}' is not one of the cards to arrange"))?;
                order.push(gid);
            }
            game.submit(Decision::OrderLibraryCards { order })
                .map_err(|e| anyhow::Error::new(e).context("Failed to arrange the library"))?;
            let _ = game.advance();
        }
        ScenarioCmd::RememberLibraryTop(seat) => {
            let id = game.players[seat - 1].library.top().map(|g| g.id.0);
            REMEMBERED_TOP.with(|c| c.set(id));
        }
        ScenarioCmd::ExpectLibraryTopObject { seat, same } => {
            let id = game.players[seat - 1].library.top().map(|g| g.id.0);
            let remembered = REMEMBERED_TOP.with(|c| c.get());
            if (id == remembered) != same {
                return Err(anyhow!(
                    "The top of seat {seat} library is {id:?}, the noted object was {remembered:?}"
                ));
            }
        }
        ScenarioCmd::ExpectSeenLibraryTop {
            viewer,
            owner,
            name,
        } => {
            let view = game.seat_view(viewer - 1);
            let seen =
                view.players[owner - 1]
                    .library_top
                    .as_ref()
                    .and_then(|g| match &g.state.kind {
                        Some(mtg_core::object::ObjectKind::Card(cid)) => {
                            game.catalog.peek(cid).map(|d| d.face.name.clone())
                        }
                        _ => None,
                    });
            if seen != name {
                return Err(anyhow!(
                    "Seat {viewer} sees the top of seat {owner} library as {seen:?}, expected {name:?}"
                ));
            }
        }
        ScenarioCmd::ExpectLibraryTop { seat, names } => {
            let top: Vec<String> = game.players[seat - 1]
                .library
                .iter_top_to_bottom()
                .take(names.len())
                .filter_map(|g| match &g.state.kind {
                    ObjectKind::Card(cid) => game.catalog.peek(cid).map(|d| d.face.name.clone()),
                    _ => None,
                })
                .collect();
            if top != names {
                return Err(anyhow!(
                    "The top of seat {seat} library is {top:?}, expected {names:?}"
                ));
            }
        }
        ScenarioCmd::AnswerShortcut { shorten } => {
            let decision = match shorten {
                Some(times) => Decision::ShortenShortcut { times },
                None => Decision::AcceptShortcut,
            };
            game.submit(decision)
                .map_err(|e| anyhow::Error::new(e).context("Failed to answer the shortcut"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectRefused(inner) => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let before = game.pending_request.clone();
            match execute_step(game, &inner) {
                Ok(()) => return Err(anyhow!("The engine let a refused step happen")),
                Err(e) if e.downcast_ref::<DecisionError>().is_some() => {}
                Err(e) => return Err(e.context("The step failed, but not by an engine refusal")),
            }
            if game.pending_request != before {
                return Err(anyhow!("A refused step changed the question"));
            }
        }
        ScenarioCmd::ExpectCancelRefused => {
            let before = game.pending_request.clone();
            if game.submit(Decision::CancelCast).is_ok() {
                return Err(anyhow!("The engine let a mandatory choice be cancelled"));
            }
            if game.pending_request != before {
                return Err(anyhow!("A refused cancel changed the question"));
            }
        }
        ScenarioCmd::ExpectCannotTurnUp { seat, name } => {
            let gid = find_card_on_battlefield(game, seat - 1, &name)
                .ok_or_else(|| anyhow!("'{name}' not found on seat {seat} battlefield"))?;
            let Some(DecisionRequest::Priority { actions, .. }) = &game.pending_request else {
                return Err(anyhow!("Seat {seat} does not have priority"));
            };
            let offered = actions.iter().any(|a| {
                matches!(
                    a,
                    mtg_core::PriorityAction::Special {
                        group_id,
                        action: mtg_core::decision::SpecialActionKind::TurnFaceUp { .. },
                    } if *group_id == gid
                )
            });
            if offered {
                return Err(anyhow!("Seat {seat} can turn '{name}' face up"));
            }
        }
        ScenarioCmd::ExpectActiveSeat(seat) => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            if game.active_player != seat - 1 {
                return Err(anyhow!(
                    "Seat {} is the active player (turn {}, {:?}), expected seat {seat}",
                    game.active_player + 1,
                    game.turn_number,
                    game.step
                ));
            }
        }
        ScenarioCmd::KeepHands => {
            let mut guard = 0;
            while matches!(
                game.pending_request,
                Some(DecisionRequest::Mulligan { .. }) | None
            ) && game.stage == GameStage::Mulligan
                && guard < 16
            {
                if game.pending_request.is_none() {
                    let _ = game.advance();
                    continue;
                }
                game.submit(Decision::Keep)
                    .map_err(|e| anyhow::Error::new(e).context("Failed to keep a hand"))?;
                let _ = game.advance();
                guard += 1;
            }
        }
        ScenarioCmd::KeepLegend { option } => {
            let Some(DecisionRequest::ChooseLegend { options, .. }) = game.pending_request.clone()
            else {
                return Err(anyhow!("No legend rule question is pending"));
            };
            let keep = *options
                .get(option)
                .ok_or_else(|| anyhow!("The legend rule question has no pile {}", option + 1))?;
            game.submit(Decision::ChooseLegend { keep }).map_err(|e| {
                anyhow::Error::new(e).context("Failed to keep a legendary permanent")
            })?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseAttachment(choice) => {
            let target = match choice {
                Some((seat, name)) => Some(
                    find_card_on_battlefield(game, seat - 1, &name).ok_or_else(|| {
                        anyhow!("Permanent '{name}' to enchant not found on seat {seat}")
                    })?,
                ),
                None => None,
            };
            game.submit(Decision::ChooseAttachment { target })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose what to enchant"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseAttackTarget(seat, name) => {
            let target = match name {
                None => mtg_core::AttackTarget::Player(seat - 1),
                Some(name) => {
                    let gid = find_card_on_battlefield(game, seat - 1, &name).ok_or_else(|| {
                        anyhow!("Permanent '{name}' to attack not found on seat {seat}")
                    })?;
                    let is_battle = game.battlefield.find(gid).is_some_and(|g| {
                        game.compute_characteristics(g)
                            .card_types
                            .contains(&mtg_ir::card_type::CardType::Battle)
                    });
                    if is_battle {
                        mtg_core::AttackTarget::Battle(gid)
                    } else {
                        mtg_core::AttackTarget::Planeswalker(gid)
                    }
                }
            };
            game.submit(Decision::ChooseAttackTarget { target })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose what to attack"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectCombatState {
            name,
            state,
            defender,
        } => {
            let group = game
                .battlefield
                .groups
                .iter()
                .find(|g| group_has_name(game, g, &name))
                .ok_or_else(|| anyhow!("Permanent '{name}' not found on battlefield"))?;
            let attacking = game.attacks.iter().find(|a| a.attacker_group == group.id);
            let blocked = game.blocked_attackers.contains(&group.id);
            let ok = match state.as_str() {
                "attacking" => group.state.attacking.is_some() && attacking.is_some(),
                "not attacking" => group.state.attacking.is_none() && attacking.is_none(),
                "blocking" => group.state.blocking.is_some(),
                "not blocking" => group.state.blocking.is_none(),
                "blocked" => blocked,
                "not blocked" => !blocked,
                "unblocked" => attacking.is_some() && !blocked,
                "not unblocked" => attacking.is_none() || blocked,
                other => return Err(anyhow!("Unknown combat state '{other}'")),
            };
            if !ok {
                return Err(anyhow!(
                    "'{name}' is not {state} (attacking: {:?}, blocking: {:?}, blocked: {blocked})",
                    group.state.attacking,
                    group.state.blocking
                ));
            }
            if let Some(seat) = defender
                && attacking.is_none_or(|a| a.defender_seat != seat - 1)
            {
                return Err(anyhow!("'{name}' does not attack seat {seat}"));
            }
        }
        ScenarioCmd::ChooseDungeon(name) => {
            let card_id = name.to_lowercase().replace(' ', "-");
            game.submit(Decision::ChooseDungeon { card_id })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose a dungeon"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseRoom(name) => {
            let Some(DecisionRequest::ChooseRoom { dungeon, .. }) = game.pending_request.clone()
            else {
                return Err(anyhow!("No room question is pending"));
            };
            let room = game
                .command
                .find(dungeon)
                .and_then(|g| game.get_card_def(&g.state.kind))
                .and_then(|d| d.face.rooms.iter().position(|r| r.name == name))
                .ok_or_else(|| anyhow!("Room '{name}' not found in the dungeon"))?;
            game.submit(Decision::ChooseRoom { room })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose a room"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectDungeon { seat, dungeon } => {
            let found = game.command.groups.iter().find_map(|g| {
                let room = g.state.venture_room?;
                if g.state.owner.0 != seat - 1 {
                    return None;
                }
                let def = game.get_card_def(&g.state.kind)?;
                Some(crate::parser::DungeonRoom {
                    dungeon: def.name.clone(),
                    room: def.face.rooms.get(room)?.name.clone(),
                })
            });
            if found != dungeon {
                return Err(anyhow!(
                    "Expected seat {seat} dungeon {dungeon:?}, found {found:?}"
                ));
            }
        }
        ScenarioCmd::ExpectDungeonsCompleted { seat, count } => {
            let done = game.players[seat - 1].dungeons_completed;
            if done != count {
                return Err(anyhow!(
                    "Expected seat {seat} to have completed {count} dungeons, found {done}"
                ));
            }
        }
        ScenarioCmd::ChooseDamageSource(seat, name) => {
            let source = find_card_on_battlefield(game, seat - 1, &name)
                .or_else(|| {
                    game.stack
                        .iter_top_to_bottom()
                        .find_map(|g| match &g.state.kind {
                            ObjectKind::Card(cid)
                                if g.state.controller.0 == seat - 1
                                    && game.catalog.peek(cid).is_some_and(|def| {
                                        def.active_name(&g.state).eq_ignore_ascii_case(&name)
                                    }) =>
                            {
                                Some(g.id)
                            }
                            _ => None,
                        })
                })
                .or_else(|| {
                    game.stack
                        .iter_top_to_bottom()
                        .find_map(|g| match &g.state.kind {
                            ObjectKind::Ability(ability)
                                if g.state.controller.0 == seat - 1
                                    && ability.source_card_id.as_ref().is_some_and(|cid| {
                                        game.catalog
                                            .peek(cid)
                                            .is_some_and(|def| def.name.eq_ignore_ascii_case(&name))
                                    }) =>
                            {
                                Some(g.id)
                            }
                            _ => None,
                        })
                })
                .ok_or_else(|| {
                    anyhow!(
                        "'{name}' of seat {seat} is neither on the battlefield nor on the stack"
                    )
                })?;
            game.submit(Decision::ChooseDamageSource { source })
                .map_err(|e| {
                    anyhow::Error::new(e).context("Failed to choose the source of damage")
                })?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseReplacement(name) => {
            let Some(DecisionRequest::ChooseReplacement { options, .. }) = &game.pending_request
            else {
                return Err(anyhow!("No choice of a replacement effect is pending"));
            };
            let option_index = options
                .iter()
                .position(|o| o.source_name.eq_ignore_ascii_case(&name))
                .ok_or_else(|| anyhow!("No effect of '{name}' is among the options"))?;
            game.submit(Decision::ChooseReplacement { option_index })
                .map_err(|e| {
                    anyhow::Error::new(e).context("Failed to choose the replacement effect")
                })?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseGraveyardCards(names) => {
            let Some(DecisionRequest::ChooseGraveyardCards { seat, options, .. }) =
                &game.pending_request
            else {
                return Err(anyhow!("No choice of graveyard cards is pending"));
            };
            let mut choices = Vec::new();
            for name in &names {
                let id = options
                    .iter()
                    .copied()
                    .find(|id| {
                        game.players[*seat].graveyard.find(*id).is_some_and(|g| {
                            matches!(&g.state.kind, ObjectKind::Card(cid)
                            if game.catalog.peek(cid).is_some_and(|def| {
                                def.active_name(&g.state).eq_ignore_ascii_case(name)
                            }))
                        })
                    })
                    .ok_or_else(|| anyhow!("'{name}' is not one of the cards offered"))?;
                choices.push(id);
            }
            game.submit(Decision::ChooseGraveyardCards { choices })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose the cards"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseNamedText(name) => {
            if !matches!(
                game.pending_request,
                Some(DecisionRequest::ChooseNamed { .. })
            ) {
                return Err(anyhow!("No choice of a value is pending"));
            }
            game.submit(Decision::ChooseNamed {
                choice: 0,
                name: Some(name.clone()),
            })
            .map_err(|e| anyhow::Error::new(e).context(format!("Failed to choose '{name}'")))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseNamed(option) => {
            if let (Some(DecisionRequest::ChooseX { .. }), Ok(amount)) =
                (&game.pending_request, option.parse::<i64>())
            {
                game.submit(Decision::ChooseX {
                    x_value: Qty::from(amount),
                })
                .map_err(|e| {
                    anyhow::Error::new(e).context(format!("Failed to choose the amount {amount}"))
                })?;
                let _ = game.advance();
                return Ok(());
            }
            let Some(DecisionRequest::ChooseNamed { options, .. }) = &game.pending_request else {
                return Err(anyhow!("No choice of a value is pending"));
            };
            let label = |value: &mtg_ir::ChosenValue| match value {
                mtg_ir::ChosenValue::Word { word, .. } => word.to_lowercase(),
                mtg_ir::ChosenValue::Color { color: c } => format!("{c:?}").to_lowercase(),
                mtg_ir::ChosenValue::CardType { card_type: t } => format!("{t:?}").to_lowercase(),
                mtg_ir::ChosenValue::CreatureType { creature_type } => creature_type.to_lowercase(),
                mtg_ir::ChosenValue::CardName { name, .. } => name.to_lowercase(),
                mtg_ir::ChosenValue::Characteristics { option, .. } => {
                    format!("{}/{}", option.power, option.toughness)
                }
                mtg_ir::ChosenValue::Player { seat } => format!("seat {}", seat + 1),
                mtg_ir::ChosenValue::Paid { paid: true } => "pay".to_string(),
                mtg_ir::ChosenValue::Paid { paid: false } => "decline".to_string(),
                mtg_ir::ChosenValue::Amount { amount } => amount.to_string(),
                mtg_ir::ChosenValue::Object { id } => format!("object {id}"),
                mtg_ir::ChosenValue::Sector { sector } => sector.name().to_string(),
            };
            let option_clean = option.trim().trim_matches('"').to_lowercase();
            let choice = options
                .iter()
                .position(|value| label(value) == option_clean)
                .ok_or_else(|| anyhow!("'{option}' is not one of the options"))?;
            game.submit(Decision::ChooseNamed { choice, name: None })
                .map_err(|e| {
                    anyhow::Error::new(e).context(format!("Failed to choose '{option}'"))
                })?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseHandCards(names) => {
            let Some(DecisionRequest::ChooseHandCards { seat, options, .. }) =
                &game.pending_request
            else {
                return Err(anyhow!("No choice of cards in hand is pending"));
            };
            let choices = names
                .iter()
                .map(|name| {
                    let named = || {
                        game.players[*seat]
                            .hand
                            .groups
                            .iter()
                            .filter(|g| group_has_name(game, g, name))
                    };
                    named()
                        .find(|g| options.contains(&g.id))
                        .or_else(|| named().next())
                        .map(|g| g.id)
                        .ok_or_else(|| anyhow!("'{name}' is not one of the cards offered"))
                })
                .collect::<Result<Vec<_>>>()?;
            game.submit(Decision::ChooseHandCards { choices })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose the cards"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseBehold(name) => {
            let Some(DecisionRequest::ChooseBehold { seat, .. }) = &game.pending_request else {
                return Err(anyhow!("No behold choice is pending"));
            };
            let choice = match name {
                Some(name) => Some(
                    game.players[*seat]
                        .hand
                        .groups
                        .iter()
                        .chain(game.battlefield.groups.iter())
                        .find(|g| group_has_name(game, g, &name))
                        .map(|g| g.id)
                        .ok_or_else(|| {
                            anyhow!("'{name}' is not in the hand or on the battlefield")
                        })?,
                ),
                None => None,
            };
            game.submit(Decision::ChooseBehold { choice })
                .map_err(|e| anyhow::Error::new(e).context("Failed to behold"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseProliferate(targets) => {
            let Some(DecisionRequest::ChooseProliferate {
                permanent_options, ..
            }) = game.pending_request.clone()
            else {
                return Err(anyhow!("No proliferate choice is pending"));
            };
            let mut permanents = Vec::new();
            let mut players = Vec::new();
            for (target, copies) in targets {
                match target {
                    TargetArg::Object { seat, name } => {
                        let gid =
                            find_card_on_battlefield(game, seat - 1, &name).ok_or_else(|| {
                                anyhow!(
                                    "Permanent '{name}' to proliferate not found on seat {seat}"
                                )
                            })?;
                        let pile = permanent_options
                            .iter()
                            .find(|(option, _)| *option == gid)
                            .map_or(Qty::ONE, |(_, pile)| pile.clone());
                        permanents.push((gid, copies.unwrap_or(pile)));
                    }
                    TargetArg::Player(seat) => players.push(seat - 1),
                }
            }
            game.submit(Decision::ChooseProliferate {
                permanents,
                players,
            })
            .map_err(|e| anyhow::Error::new(e).context("Failed to proliferate"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChoosePermanent(seat, name) => {
            let Some(DecisionRequest::ChoosePermanent { .. }) = &game.pending_request else {
                return Err(anyhow!("No permanent choice is pending"));
            };
            let choice = find_card_on_battlefield(game, seat - 1, &name)
                .ok_or_else(|| anyhow!("Permanent '{name}' to choose not found on seat {seat}"))?;
            game.submit(Decision::ChoosePermanent { choice })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose permanent"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseExert(names) => {
            let Some(DecisionRequest::ChooseExert { seat, .. }) = &game.pending_request else {
                return Err(anyhow!("No exert choice is pending"));
            };
            let seat = *seat;
            let chosen = names
                .into_iter()
                .map(|(name, qty)| {
                    find_card_on_battlefield(game, seat, &name)
                        .map(|gid| (gid, Qty::from(qty)))
                        .ok_or_else(|| anyhow!("Creature '{name}' to exert not found"))
                })
                .collect::<Result<Vec<_>>>()?;
            game.submit(Decision::ChooseExert { chosen })
                .map_err(|e| anyhow::Error::new(e).context("Failed to exert"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChoosePlayer(seat) => {
            game.submit(Decision::ChoosePlayer { choice: seat - 1 })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose a player"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseVote(choice) => {
            let Some(DecisionRequest::ChooseVote { .. }) = &game.pending_request else {
                return Err(anyhow!("No vote is pending"));
            };
            game.submit(Decision::ChooseVote { choice })
                .map_err(|e| anyhow::Error::new(e).context("Failed to vote"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseEffectOption(choice) => {
            let Some(DecisionRequest::ChooseEffectOption { .. }) = &game.pending_request else {
                return Err(anyhow!("No option choice is pending"));
            };
            game.submit(Decision::ChooseEffectOption { choice })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose option"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseTimeTravel(named) => {
            let Some(DecisionRequest::ChooseTimeTravel { options, .. }) = &game.pending_request
            else {
                return Err(anyhow!("No time travel choice is pending"));
            };
            let mut choices = Vec::new();
            for (name, add) in named {
                let found = options
                    .iter()
                    .find(|(gid, _)| game.group_name(*gid) == name)
                    .map(|(gid, _)| *gid)
                    .ok_or_else(|| anyhow!("Time travel object '{name}' not found"))?;
                choices.push((found, add));
            }
            game.submit(Decision::ChooseTimeTravel { choices })
                .map_err(|e| anyhow::Error::new(e).context("Failed to time travel"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseOptionalCosts(times) => {
            game.submit(Decision::ChooseOptionalCosts { times })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose optional costs"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ConvokeWith(named) => {
            for name in named {
                let Some(DecisionRequest::PayMana { convoke, .. }) = &game.pending_request else {
                    return Err(anyhow!("No cost is waiting to be paid"));
                };
                let group_id = convoke
                    .iter()
                    .copied()
                    .find(|id| game.group_name(*id) == name)
                    .ok_or_else(|| anyhow!("'{name}' cannot convoke this spell"))?;
                game.submit(Decision::ConvokeWith { group_id })
                    .map_err(|e| anyhow::Error::new(e).context("Failed to convoke"))?;
            }
            let _ = game.advance();
        }
        ScenarioCmd::TeamUpWith(named) => {
            let Some(DecisionRequest::ChooseCrew { options, .. }) = &game.pending_request else {
                return Err(anyhow!("No creatures are asked for"));
            };
            let mut choices: Vec<(GroupId, Qty)> = Vec::new();
            for name in named {
                let found = options
                    .iter()
                    .find(|(gid, _, _)| game.group_name(*gid) == name)
                    .map(|(gid, _, _)| *gid)
                    .ok_or_else(|| anyhow!("Creature '{name}' cannot be tapped for this"))?;
                match choices.iter_mut().find(|(gid, _)| *gid == found) {
                    Some((_, qty)) => *qty += Qty::ONE,
                    None => choices.push((found, Qty::ONE)),
                }
            }
            game.submit(Decision::ChooseCrew { choices })
                .map_err(|e| anyhow::Error::new(e).context("Failed to tap the creatures"))?;
            let _ = game.advance();
        }
        ScenarioCmd::PaySymbolWithLife(color) => {
            game.submit(Decision::PaySymbolWithLife { color })
                .map_err(|e| anyhow::Error::new(e).context("Failed to pay a symbol with life"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectSymbolNeedsMana(color) => {
            let Some(DecisionRequest::PayMana {
                payable_with_life, ..
            }) = &game.pending_request
            else {
                return Err(anyhow!("No cost is waiting to be paid"));
            };
            if payable_with_life.contains(&color) {
                return Err(anyhow!("A {color:?} symbol can be paid with life"));
            }
        }
        ScenarioCmd::ChooseWaterbend(named) => {
            let Some(DecisionRequest::ChooseWaterbend { options, .. }) = &game.pending_request
            else {
                return Err(anyhow!("No waterbend choice is pending"));
            };
            let mut choices: Vec<(GroupId, Qty)> = Vec::new();
            for name in named {
                let found = options
                    .iter()
                    .find(|(gid, _)| game.group_name(*gid) == name)
                    .map(|(gid, _)| *gid)
                    .ok_or_else(|| anyhow!("Waterbend permanent '{name}' not found"))?;
                if let Some((_, q)) = choices.iter_mut().find(|(g, _)| *g == found) {
                    *q += Qty::ONE;
                } else {
                    choices.push((found, Qty::ONE));
                }
            }
            game.submit(Decision::ChooseWaterbend { choices })
                .map_err(|e| anyhow::Error::new(e).context("Failed to waterbend"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseCopy(choice) => {
            let choice = match choice {
                Some((seat, name)) => Some(
                    find_card_on_battlefield(game, seat - 1, &name).ok_or_else(|| {
                        anyhow!("Permanent '{name}' to copy not found on seat {seat}")
                    })?,
                ),
                None => None,
            };
            game.submit(Decision::ChooseCopy { choice })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose what to copy"))?;
            let _ = game.advance();
        }
        ScenarioCmd::AdvanceTo { turn, step } => {
            let (_, step) = parse_step(&step)?;
            let mut answers = 0;
            loop {
                let request = game.advance();
                if game.turn_number == turn && game.step == step {
                    break;
                }
                let answer = match request {
                    DecisionRequest::Priority { .. } => Decision::PassPriority,
                    DecisionRequest::OrderTriggers { groups, .. } => Decision::OrderTriggers {
                        order: (0..groups.len()).collect(),
                    },
                    DecisionRequest::DeclareAttackers { .. } => game
                        .required_combat_decision()
                        .unwrap_or(Decision::DeclareAttackers {
                            attacks: Vec::new(),
                            bands: Vec::new(),
                        }),
                    DecisionRequest::DeclareBlockers { .. } => {
                        Decision::DeclareBlockers { blocks: Vec::new() }
                    }
                    other => {
                        anyhow::bail!("The game waits for {other:?} before it reaches that step")
                    }
                };
                game.submit(answer)?;
                answers += 1;
                if answers > 1000 {
                    anyhow::bail!("The game never reaches turn {turn} {step:?}");
                }
            }
        }
        ScenarioCmd::PassAll => {
            let had_stack = !game.stack.is_empty();
            let had_combat = (!game.attacks.is_empty() || game.step.phase() == Phase::Combat)
                && game.step != Step::EndOfCombat;
            let mut passes = 0;
            while passes < 100 {
                if had_stack
                    && game.stack.is_empty()
                    && game.pending_triggers.is_empty()
                    && game.game_events.is_empty()
                    && !had_combat
                {
                    break;
                }
                if had_combat
                    && (passes > 0 || game.stack.is_empty())
                    && (game.step == Step::EndOfCombat
                        || game.step == Step::PostCombatMain
                        || matches!(game.stage, GameStage::Over(_)))
                {
                    break;
                }
                if !had_stack && !had_combat && passes >= game.players.len() {
                    break;
                }
                let req = game.advance();
                if had_combat && game.step == Step::EndOfCombat {
                    break;
                }
                match req {
                    DecisionRequest::Priority { .. } => {
                        game.submit(Decision::PassPriority)?;
                        passes += 1;
                    }
                    DecisionRequest::OrderTriggers { groups, .. } => {
                        let order = (0..groups.len()).collect();
                        game.submit(Decision::OrderTriggers { order })?;
                    }
                    DecisionRequest::DeclareAttackers { .. } => {
                        game.submit(Decision::DeclareAttackers {
                            attacks: Vec::new(),
                            bands: Vec::new(),
                        })?;
                    }
                    DecisionRequest::DeclareBlockers { .. } => {
                        game.submit(Decision::DeclareBlockers { blocks: Vec::new() })?;
                    }
                    DecisionRequest::PayMana { .. } => {
                        game.submit(Decision::PayMana { auto: true })?;
                    }
                    DecisionRequest::AssignCombatDamage { choices, .. } => {
                        let assignments = choices.into_iter().map(|c| c.suggested).collect();
                        game.submit(Decision::AssignCombatDamage { assignments })?;
                    }
                    DecisionRequest::GameOver(_) => break,
                    _ => break,
                }
            }
            let _ = game.advance();
        }
        ScenarioCmd::DivideAmount(parts) => {
            game.submit(Decision::ChooseDivision { parts })
                .map_err(|e| anyhow::Error::new(e).context("Failed to divide the amount"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseCommandZone(move_it) => {
            game.submit(Decision::ChooseCommandZone { move_it })
                .map_err(|e| {
                    anyhow::Error::new(e).context("Failed to answer the command zone question")
                })?;
            let _ = game.advance();
        }
        ScenarioCmd::TakeCompanion => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let seat = game.priority_player.unwrap_or(game.active_player);
            let group_id = game
                .outside_game
                .groups
                .iter()
                .find(|g| g.state.owner.0 == seat)
                .map(|g| g.id)
                .ok_or_else(|| anyhow!("No companion outside the game for seat {}", seat + 1))?;
            game.submit(Decision::TakeCompanion { group_id })
                .map_err(|e| {
                    anyhow::Error::new(e).context("Failed to take companion from outside the game")
                })?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseOptional(accept) => {
            game.submit(Decision::ChooseOptional { accept })
                .map_err(|e| {
                    anyhow::Error::new(e).context("Failed to answer the optional ability")
                })?;
            let _ = game.advance();
        }
        ScenarioCmd::Discard(names) => {
            let (seat, pays_a_cost) = match game.pending_request {
                Some(DecisionRequest::DiscardToHandSize { seat, .. }) => (seat, false),
                Some(DecisionRequest::ChooseHandCards {
                    seat,
                    purpose: mtg_core::decision::HandCardsPurpose::Discard,
                    ..
                }) => (seat, true),
                _ => return Err(anyhow!("No discard is waiting for a choice")),
            };
            let mut card_ids = Vec::new();
            for name in &names {
                card_ids.push(
                    find_card_in_hand(game, seat, name).ok_or_else(|| {
                        anyhow!("Card '{name}' not found in seat {} hand", seat + 1)
                    })?,
                );
            }
            let decision = if pays_a_cost {
                Decision::ChooseHandCards { choices: card_ids }
            } else {
                Decision::Discard { card_ids }
            };
            game.submit(decision)
                .map_err(|e| anyhow::Error::new(e).context("Failed to discard"))?;
            let _ = game.advance();
        }
        ScenarioCmd::SeparatePilesStep(first_pile) => {
            game.submit(Decision::SeparatePiles { first_pile })
                .map_err(|e| anyhow::Error::new(e).context("Failed to separate piles"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseSectorStep(sectors) => {
            let Some(DecisionRequest::ChooseSector { creatures, .. }) =
                game.pending_request.clone()
            else {
                return Err(anyhow!("No sector question is pending"));
            };
            let mut rest = sectors.into_iter();
            let mut answer = Vec::new();
            for (gid, n) in creatures {
                let picks: Vec<_> = (0..n)
                    .map(|_| rest.next().unwrap_or(crate::parser::Sector::Alpha))
                    .collect();
                answer.push((gid, picks));
            }
            game.submit(Decision::ChooseSector { sectors: answer })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose sectors"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectSector { name, sector } => {
            let found = game.battlefield.groups.iter().any(|g| {
                game.public_object_name(&g.state)
                    .eq_ignore_ascii_case(&name)
                    && g.state.sector == Some(sector)
            });
            if !found {
                return Err(anyhow!("No '{name}' is in the {} sector", sector.name()));
            }
        }
        ScenarioCmd::ChoosePartyStep(names) => {
            let mut creatures = Vec::new();
            for name in &names {
                let seat = game
                    .pending_request
                    .as_ref()
                    .and_then(|r| r.seat())
                    .ok_or_else(|| anyhow!("No decision is pending"))?;
                let group = game
                    .battlefield
                    .groups
                    .iter()
                    .find(|g| {
                        game.effective_controller(g) == seat
                            && game.public_object_name(&g.state).eq_ignore_ascii_case(name)
                            && creatures.iter().filter(|c| **c == g.id).count()
                                < g.qty.to_usize().unwrap_or(1)
                    })
                    .ok_or_else(|| anyhow!("Seat {} has no '{name}' for the party", seat + 1))?;
                creatures.push(group.id);
            }
            game.submit(Decision::ChooseParty { creatures })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose a party"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseFaceStep(name) => {
            let Some(DecisionRequest::ChooseFace { options, .. }) = &game.pending_request else {
                return Err(anyhow!("No face choice is pending"));
            };
            let choice_index = options
                .iter()
                .position(|opt| opt.name.eq_ignore_ascii_case(&name))
                .ok_or_else(|| anyhow!("No face named '{name}' among the options"))?;
            game.submit(Decision::ChooseFace { choice_index })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose a face"))?;
            let _ = game.advance();
        }
        ScenarioCmd::SpecialStep { name, door, cost } => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let seat = game.priority_player.unwrap_or(game.active_player);
            let group = game
                .battlefield
                .groups
                .iter()
                .find(|g| {
                    game.effective_controller(g) == seat
                        && group_has_name(game, g, &name)
                        && (door.is_some() || g.state.face_down)
                })
                .ok_or_else(|| anyhow!("Seat {} controls no '{name}'", seat + 1))?;
            let special = match door {
                Some(door) => mtg_core::decision::SpecialActionKind::UnlockDoor { door },
                None => face_up_action(game, group.id, cost.as_deref())
                    .ok_or_else(|| anyhow!("'{name}' cannot be turned face up that way"))?,
            };
            game.submit(Decision::Special {
                group_id: group.id,
                special,
            })
            .map_err(|e| {
                anyhow::Error::new(e)
                    .context(format!("Failed to take the special action on '{name}'"))
            })?;
            let _ = game.advance();
        }
        ScenarioCmd::PlotStep(name) => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let seat = game.priority_player.unwrap_or(game.active_player);
            let (group_id, special) = plot_action(game, seat, &name)
                .ok_or_else(|| anyhow!("Seat {} cannot plot '{name}'", seat + 1))?;
            game.submit(Decision::Special { group_id, special })
                .map_err(|e| anyhow::Error::new(e).context(format!("Failed to plot '{name}'")))?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectCannotPlot { seat, name } => {
            find_card_in_hand(game, seat - 1, &name)
                .or_else(|| find_card_on_library_top(game, seat - 1, &name))
                .ok_or_else(|| {
                    anyhow!("'{name}' not found in the hand or on the library of seat {seat}")
                })?;
            if plot_action(game, seat - 1, &name).is_some() {
                return Err(anyhow!("Seat {seat} can plot '{name}'"));
            }
        }
        ScenarioCmd::ForetellStep(name) => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let seat = game.priority_player.unwrap_or(game.active_player);
            let (group_id, special) = foretell_action(game, seat, &name)
                .ok_or_else(|| anyhow!("Seat {} cannot foretell '{name}'", seat + 1))?;
            game.submit(Decision::Special { group_id, special })
                .map_err(|e| {
                    anyhow::Error::new(e).context(format!("Failed to foretell '{name}'"))
                })?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectCannotForetell { seat, name } => {
            find_card_in_hand(game, seat - 1, &name)
                .ok_or_else(|| anyhow!("'{name}' not found in the hand of seat {seat}"))?;
            if foretell_action(game, seat - 1, &name).is_some() {
                return Err(anyhow!("Seat {seat} can foretell '{name}'"));
            }
        }
        ScenarioCmd::SuspendStep(name) => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let seat = game.priority_player.unwrap_or(game.active_player);
            let (group_id, special) = suspend_action(game, seat, &name)
                .ok_or_else(|| anyhow!("Seat {} cannot suspend '{name}'", seat + 1))?;
            game.submit(Decision::Special { group_id, special })
                .map_err(|e| {
                    anyhow::Error::new(e).context(format!("Failed to suspend '{name}'"))
                })?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectCannotSuspend { seat, name } => {
            find_card_in_hand(game, seat - 1, &name)
                .ok_or_else(|| anyhow!("'{name}' not found in the hand of seat {seat}"))?;
            if suspend_action(game, seat - 1, &name).is_some() {
                return Err(anyhow!("Seat {seat} can suspend '{name}'"));
            }
        }
        ScenarioCmd::ChooseDoorStep(door) => {
            game.submit(Decision::ChooseDoor { door })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose a door"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectSeesHand {
            seat,
            of_seat,
            sees,
        } => {
            let view = game.seat_view(seat - 1);
            let shown = view
                .players
                .get(of_seat - 1)
                .is_some_and(|p| p.hand.is_some());
            if shown != sees {
                return Err(anyhow!(
                    "Seat {seat} {} the hand of seat {of_seat}, expected the opposite",
                    if shown { "sees" } else { "does not see" }
                ));
            }
        }
        ScenarioCmd::ExpectSees { seat, name, sees } => {
            let view = game.seat_view(seat - 1);
            let shown = if let Some(gid) = game
                .battlefield
                .groups
                .iter()
                .find(|g| group_has_name(game, g, &name))
                .map(|g| g.id)
            {
                view.battlefield
                    .iter()
                    .find(|g| g.id == gid)
                    .is_some_and(|g| g.state.kind.is_some())
            } else if let Some(gid) = game
                .command
                .groups
                .iter()
                .find(|g| group_has_name(game, g, &name))
                .map(|g| g.id)
            {
                view.command
                    .iter()
                    .find(|g| g.id == gid)
                    .is_some_and(|g| g.state.kind.is_some())
            } else {
                return Err(anyhow!(
                    "No '{name}' on the battlefield or in the command zone"
                ));
            };
            if shown != sees {
                return Err(anyhow!(
                    "Seat {seat} {} the card of '{name}', expected the opposite",
                    if shown { "sees" } else { "does not see" }
                ));
            }
        }
        ScenarioCmd::ExpectSeesFlipped {
            seat,
            name,
            flipped,
        } => {
            let view = game.seat_view(seat - 1);
            let gid = game
                .battlefield
                .groups
                .iter()
                .find(|g| group_has_name(game, g, &name))
                .map(|g| g.id)
                .ok_or_else(|| anyhow!("No '{name}' on the battlefield"))?;
            let shown = view
                .battlefield
                .iter()
                .find(|g| g.id == gid)
                .is_some_and(|g| g.state.flipped);
            if shown != flipped {
                return Err(anyhow!(
                    "Seat {seat} sees '{name}' as {}, expected {}",
                    if shown { "flipped" } else { "unflipped" },
                    if flipped { "flipped" } else { "unflipped" }
                ));
            }
        }
        ScenarioCmd::ExpectLogLine {
            seat,
            text,
            present,
        } => {
            let log = game.seat_log(seat - 1);
            if log.iter().any(|line| line.contains(&text)) != present {
                return Err(anyhow!(
                    "Seat {seat} log has {} line with '{text}'; it has {log:?}",
                    if present { "no" } else { "a" }
                ));
            }
        }
        ScenarioCmd::ExpectFaceDown { name, face_down } => {
            let group = game
                .battlefield
                .groups
                .iter()
                .find(|g| group_has_name(game, g, &name))
                .ok_or_else(|| anyhow!("No '{name}' on the battlefield"))?;
            if group.state.face_down != face_down {
                return Err(anyhow!(
                    "'{name}' is face {}, expected face {}",
                    if group.state.face_down { "down" } else { "up" },
                    if face_down { "down" } else { "up" }
                ));
            }
        }
        ScenarioCmd::ExpectFaceDownCount { seat, count } => {
            let actual: usize = game
                .battlefield
                .groups
                .iter()
                .filter(|g| g.state.face_down && game.effective_controller(g) == seat - 1)
                .map(|g| g.qty.to_usize().unwrap_or(1))
                .sum();
            if actual != count {
                return Err(anyhow!(
                    "Seat {seat} controls {actual} face-down permanents, expected {count}"
                ));
            }
        }
        ScenarioCmd::ExpectDoor {
            name,
            door,
            unlocked,
        } => {
            let group = game
                .battlefield
                .groups
                .iter()
                .find(|g| group_has_name(game, g, &name))
                .ok_or_else(|| anyhow!("No '{name}' on the battlefield"))?;
            let is_unlocked = group.state.room.is_unlocked(door);
            if is_unlocked != unlocked {
                return Err(anyhow!(
                    "The {} door of '{name}' is {}, expected {}",
                    door.name(),
                    if is_unlocked { "unlocked" } else { "locked" },
                    if unlocked { "unlocked" } else { "locked" }
                ));
            }
        }
        ScenarioCmd::ChoosePileStep(pile) => {
            game.submit(Decision::ChoosePile { pile })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose a pile"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ArrangeLibraryStep { top, other } => {
            let Some(DecisionRequest::ArrangeLibraryTop { cards, .. }) =
                game.pending_request.clone()
            else {
                return Err(anyhow!("No library arrangement is pending"));
            };
            let resolve_ids = |names: &[String]| -> Result<Vec<GroupId>, anyhow::Error> {
                if names.len() == 1 && names[0] == "__ALL__" {
                    return Ok(cards.iter().map(|c| c.group_id).collect());
                }
                let mut out = Vec::new();
                for name in names {
                    let found = cards
                        .iter()
                        .find(|c| {
                            !out.contains(&c.group_id)
                                && (c.name.eq_ignore_ascii_case(name)
                                    || game
                                        .catalog
                                        .peek(&c.card_id)
                                        .is_some_and(|d| def_has_name(d, name)))
                        })
                        .ok_or_else(|| anyhow!("Card '{name}' not shown in library arrange"))?;
                    out.push(found.group_id);
                }
                Ok(out)
            };
            let top_ids = resolve_ids(&top)?;
            let other_ids = resolve_ids(&other)?;
            game.submit(Decision::ArrangeLibraryTop {
                top: top_ids,
                other: other_ids,
            })
            .map_err(|e| anyhow::Error::new(e).context("Failed to arrange library cards"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseLibraryCardsStep(names) => {
            let Some(DecisionRequest::ChooseLibraryCards { cards, .. }) =
                game.pending_request.clone()
            else {
                return Err(anyhow!("No library card choice is pending"));
            };
            let mut chosen = Vec::new();
            for name in &names {
                let named = |c: &&mtg_core::decision::LibraryCardView| {
                    !chosen.contains(&c.group_id)
                        && (c.name.eq_ignore_ascii_case(name)
                            || game
                                .catalog
                                .peek(&c.card_id)
                                .is_some_and(|d| def_has_name(d, name)))
                };
                let found = cards
                    .iter()
                    .filter(named)
                    .find(|c| c.selectable)
                    .or_else(|| cards.iter().find(named))
                    .ok_or_else(|| anyhow!("Card '{name}' not found in library"))?;
                chosen.push(found.group_id);
            }
            game.submit(Decision::ChooseLibraryCards { chosen })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose library cards"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectShownLibraryCards(names) => {
            let Some(DecisionRequest::ChooseLibraryCards { cards, .. }) = &game.pending_request
            else {
                return Err(anyhow!("No library card choice is pending"));
            };
            let mut shown: Vec<String> = cards.iter().map(|c| c.name.to_lowercase()).collect();
            let mut wanted: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
            shown.sort();
            wanted.sort();
            if shown != wanted {
                return Err(anyhow!(
                    "Expected library cards {wanted:?}, shown {shown:?}"
                ));
            }
        }
        ScenarioCmd::ExpectLibraryShuffled(seat) => {
            let ok = game.game_events.iter().any(|e| {
                matches!(e.kind, mtg_core::GameEventKind::Shuffles { player } if player == seat - 1)
            });
            if !ok {
                return Err(anyhow!(
                    "Expected seat {seat} library to have been shuffled"
                ));
            }
        }
        ScenarioCmd::ExpectScryEvent(seat) => {
            let ok = game.game_events.iter().any(|e| {
                matches!(e.kind, mtg_core::GameEventKind::Scry { player } if player == seat - 1)
            });
            if !ok {
                return Err(anyhow!("Expected seat {seat} to have scried"));
            }
        }
        ScenarioCmd::ExpectSurveilEvent(seat) => {
            let ok = game.game_events.iter().any(|e| {
                matches!(e.kind, mtg_core::GameEventKind::Surveil { player } if player == seat - 1)
            });
            if !ok {
                return Err(anyhow!("Expected seat {seat} to have surveiled"));
            }
        }
        ScenarioCmd::ExpectSearchEvent(seat) => {
            let ok = game.game_events.iter().any(|e| {
                matches!(e.kind, mtg_core::GameEventKind::SearchesLibrary { player } if player == seat - 1)
            });
            if !ok {
                return Err(anyhow!("Expected seat {seat} to have searched a library"));
            }
        }
        ScenarioCmd::ExpectBottomLibrary { seat, card_name } => {
            let bottom = game.players[seat - 1]
                .library
                .iter_top_to_bottom()
                .last()
                .and_then(|g| match &g.state.kind {
                    ObjectKind::Card(cid) => game.catalog.peek(cid).map(|d| d.name.clone()),
                    _ => None,
                });
            if bottom.as_deref() != Some(card_name.as_str()) {
                return Err(anyhow!(
                    "Expected bottom card of seat {seat} library to be '{card_name}', got {bottom:?}"
                ));
            }
        }
        ScenarioCmd::ChooseModesStep(modes) => {
            game.submit(Decision::ChooseModes { modes })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose modes"))?;
            let _ = game.advance();
        }
        ScenarioCmd::CallCoinFlipStep(side) => {
            let coin_side = match side.to_ascii_lowercase().as_str() {
                "heads" => mtg_ir::CoinSide::Heads,
                "tails" => mtg_ir::CoinSide::Tails,
                other => return Err(anyhow!("Unknown coin side '{other}'")),
            };
            game.submit(Decision::CallCoinFlip { side: coin_side })
                .map_err(|e| anyhow::Error::new(e).context("Failed to call coin flip"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ModifyDieRollStep { option, die_index } => {
            game.submit(Decision::ModifyDieRoll {
                option_index: option,
                die_index,
            })
            .map_err(|e| anyhow::Error::new(e).context("Failed to modify die roll"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseOutsideCard { name } => {
            let Some(DecisionRequest::ChooseOutsideGameCard { cards, .. }) =
                game.pending_request.clone()
            else {
                return Err(anyhow!("No card from outside the game is waiting"));
            };
            let index = cards
                .iter()
                .position(|c| c.name.eq_ignore_ascii_case(&name))
                .ok_or_else(|| anyhow!("'{name}' is not offered from outside the game"))?;
            game.submit(Decision::ChooseOutsideGameCard {
                choice_index: index,
            })
            .map_err(|e| anyhow::Error::new(e).context("Failed to choose the outside card"))?;
            let _ = game.advance();
        }
        ScenarioCmd::RevealDrawn(reveal) => {
            game.submit(Decision::RevealDrawnCard { reveal })
                .map_err(|e| {
                    anyhow::Error::new(e).context("Failed to answer the reveal question")
                })?;
            let _ = game.advance();
        }
        ScenarioCmd::IgnoreDieRollStep(die_index) => {
            game.submit(Decision::IgnoreDieRoll { die_index })
                .map_err(|e| anyhow::Error::new(e).context("Failed to ignore die roll"))?;
            let _ = game.advance();
        }
        ScenarioCmd::SacrificeChoice(names) => {
            let Some(DecisionRequest::ChooseSacrifice { seat, .. }) = game.pending_request.clone()
            else {
                return Err(anyhow!("No sacrifice is waiting for a choice"));
            };
            let mut choices: Vec<(mtg_core::object::GroupId, Qty)> = Vec::new();
            for name in &names {
                let gid = find_card_on_battlefield(game, seat, name).ok_or_else(|| {
                    anyhow!(
                        "Permanent '{name}' not found on seat {} battlefield",
                        seat + 1
                    )
                })?;
                match choices.iter_mut().find(|(g, _)| *g == gid) {
                    Some((_, q)) => *q += &Qty::ONE,
                    None => choices.push((gid, Qty::ONE)),
                }
            }
            game.submit(Decision::ChooseSacrifice { choices })
                .map_err(|e| anyhow::Error::new(e).context("Failed to sacrifice"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseStoredDieRollsStep(indices) => {
            game.submit(Decision::ChooseStoredDieRolls { indices })
                .map_err(|e| anyhow::Error::new(e).context("Failed to reroll stored dice"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectStoredDieRolls { name, count } => {
            let found = game.battlefield.groups.iter().find(|g| {
                game.public_object_name(&g.state)
                    .eq_ignore_ascii_case(&name)
            });
            let actual = found.map_or(0, |g| g.state.stored_die_rolls.len());
            if actual != count {
                return Err(anyhow!(
                    "Expected '{name}' to have {count} stored die rolls, found {actual}"
                ));
            }
        }
        ScenarioCmd::ChoosePay(pay) => {
            let ward = matches!(game.pending_request, Some(DecisionRequest::PayWard { .. }));
            game.submit(if ward {
                Decision::PayWard { pay }
            } else {
                Decision::PayUnless { pay }
            })
            .map_err(|e| anyhow::Error::new(e).context("Failed to answer the unless cost"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseXValue(x_value) => {
            game.submit(Decision::ChooseX {
                x_value: Qty::from(x_value),
            })
            .map_err(|e| anyhow!("Failed to choose X: {e}"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ChooseColor(color) => {
            while !matches!(
                game.pending_request,
                Some(DecisionRequest::ChooseColorChoice { .. })
            ) {
                if game.stack.is_empty() {
                    break;
                }
                let req = game.advance();
                if let DecisionRequest::Priority { .. } = req {
                    game.submit(Decision::PassPriority)?;
                } else {
                    break;
                }
            }
            let c = parse_mana_color(&color)?;
            let choices = vec![(c, Qty::ONE)];
            game.submit(Decision::ChooseColorChoice { choices })?;
        }
        ScenarioCmd::ChooseColors(colors) => {
            while !matches!(
                game.pending_request,
                Some(DecisionRequest::ChooseColorChoice { .. })
            ) {
                if game.stack.is_empty() {
                    break;
                }
                let req = game.advance();
                if let DecisionRequest::Priority { .. } = req {
                    game.submit(Decision::PassPriority)?;
                } else {
                    break;
                }
            }
            let mut choices = Vec::new();
            for (c_str, count) in colors {
                let c = parse_mana_color(&c_str)?;
                choices.push((c, Qty::from(count)));
            }
            game.submit(Decision::ChooseColorChoice { choices })?;
        }
        ScenarioCmd::ExpectPiles { seat, name, piles } => {
            let s = seat - 1;
            let actual = game
                .battlefield
                .groups
                .iter()
                .filter(|g| game.effective_controller(g) == s && group_has_name(game, g, &name))
                .count();
            if actual != piles {
                return Err(anyhow!(
                    "Seat {seat} has {actual} piles of '{name}', expected {piles}"
                ));
            }
        }
        ScenarioCmd::ExpectPowerToughness {
            seat,
            name,
            power,
            toughness,
        } => {
            let s = seat - 1;
            let group = game
                .battlefield
                .groups
                .iter()
                .find(|g| game.effective_controller(g) == s && group_has_name(game, g, &name))
                .ok_or_else(|| anyhow!("Seat {seat} controls no '{name}'"))?;
            let chars = game.compute_characteristics(group);
            if (chars.power, chars.toughness) != (Some(power), Some(toughness)) {
                return Err(anyhow!(
                    "'{name}' is {:?}/{:?}, expected {power}/{toughness}",
                    chars.power,
                    chars.toughness
                ));
            }
        }
        ScenarioCmd::StartOfTurn { seat } => {
            let s = seat - 1;
            let ready: Vec<GroupId> = game
                .battlefield
                .groups
                .iter()
                .filter(|g| game.effective_controller(g) == s)
                .map(|g| g.id)
                .collect();
            for g in &mut game.battlefield.groups {
                if ready.contains(&g.id) {
                    g.state.summoning_sick = false;
                    g.state.tapped = false;
                }
            }
        }
        ScenarioCmd::ExpectSummoningSick { seat, name } => {
            let s = seat - 1;
            let group = game
                .battlefield
                .groups
                .iter()
                .find(|g| game.effective_controller(g) == s && group_has_name(game, g, &name))
                .ok_or_else(|| anyhow!("Seat {seat} controls no '{name}'"))?;
            if !group.state.summoning_sick {
                return Err(anyhow!("'{name}' is not summoning sick"));
            }
        }
        ScenarioCmd::ExpectCannotCast { seat, name } => {
            let s = seat - 1;
            if let (card, Some(mode)) = CastMode::split_from(&name) {
                let cast = ScenarioCmd::Cast {
                    name: card,
                    mode: Some(mode),
                    targets: Vec::new(),
                    sacrifice: None,
                    auto_pay: false,
                    modes: Vec::new(),
                    x: None,
                };
                return match execute_step(&mut game.clone(), &cast) {
                    Ok(()) => Err(anyhow!("Seat {seat} can cast '{name}', expected it cannot")),
                    Err(_) => Ok(()),
                };
            }
            let gid = find_card_in_hand(game, s, &name)
                .or_else(|| {
                    (0..game.players.len()).find_map(|o| find_card_in_exile(game, o, &name))
                })
                .or_else(|| find_card_in_graveyard(game, s, &name))
                .or_else(|| find_card_on_library_top(game, s, &name))
                .or_else(|| find_card_in_command_zone(game, s, &name))
                .ok_or_else(|| anyhow!("Spell '{name}' not found in seat {seat} hand or exile"))?;
            if game
                .legal_priority_actions(s)
                .contains(&PriorityAction::CastSpell { group_id: gid })
            {
                return Err(anyhow!("Seat {seat} can cast '{name}', expected it cannot"));
            }
        }
        ScenarioCmd::ExpectStat { seat, stat, value } => {
            let actual = match stat.as_str() {
                "speed" => game.players[seat - 1].speed.unwrap_or(0).to_string(),
                "designation" => game.day_night_name().to_string(),
                "starting player" => (game.starting_player + 1).to_string(),
                "stage" => match game.stage {
                    GameStage::Mulligan => "mulligan".to_string(),
                    GameStage::Play => "play".to_string(),
                    GameStage::Over(_) => "over".to_string(),
                },
                "rad counters" => game.players[seat - 1]
                    .counters
                    .get(&CounterKind::Rad)
                    .map_or("0".to_string(), |q| q.to_string()),
                "monarch" => game
                    .monarch_seat()
                    .map_or("none".to_string(), |s| (s + 1).to_string()),
                "initiative" => game
                    .initiative_seat()
                    .map_or("none".to_string(), |s| (s + 1).to_string()),
                other => return Err(anyhow!("Unknown stat '{other}'")),
            };
            if actual != value {
                return Err(anyhow!("{stat} mismatch: expected {value}, got {actual}"));
            }
        }
        ScenarioCmd::ExpectLife { seat, life } => {
            let s = seat - 1;
            let actual = &game.players[s].life;
            let expected = Qty::from(life);
            if actual != &expected {
                return Err(anyhow!(
                    "Seat {seat} life mismatch: expected {expected}, got {actual}"
                ));
            }
        }
        ScenarioCmd::ExpectMana {
            seat,
            color,
            amount,
        } => {
            let s = seat - 1;
            let c = parse_mana_color(&color)?;
            let actual = match c {
                ManaColor::White => &game.players[s].mana_pool.white,
                ManaColor::Blue => &game.players[s].mana_pool.blue,
                ManaColor::Black => &game.players[s].mana_pool.black,
                ManaColor::Red => &game.players[s].mana_pool.red,
                ManaColor::Green => &game.players[s].mana_pool.green,
                ManaColor::Colorless => &game.players[s].mana_pool.colorless,
            };
            let expected = Qty::from(amount);
            if actual != &expected {
                return Err(anyhow!(
                    "Seat {seat} {color} mana mismatch: expected {expected}, got {actual}"
                ));
            }
        }
        ScenarioCmd::ExpectZone { seat, zone, items } => {
            let s = seat - 1;
            for item in items {
                let tapped = match (item.tapped, item.untapped) {
                    (true, _) => Some(true),
                    (_, true) => Some(false),
                    _ => None,
                };
                let counters = item
                    .counters
                    .iter()
                    .map(|c| Ok((counter_kind(&c.kind)?, Qty::from(c.count))))
                    .collect::<Result<Vec<_>>>()?;
                let actual_qty =
                    if zone == "battlefield" && (tapped.is_some() || !counters.is_empty()) {
                        game.battlefield
                            .groups
                            .iter()
                            .filter(|g| {
                                game.effective_controller(g) == s
                                    && tapped.is_none_or(|tapped| g.state.tapped == tapped)
                                    && counters
                                        .iter()
                                        .all(|(kind, n)| g.state.counters.get(kind) == Some(n))
                                    && group_has_name(game, g, &item.name)
                            })
                            .fold(Qty::ZERO, |sum, g| &sum + &g.qty)
                    } else {
                        count_in_zone(game, s, &zone, &item.name)
                    };
                let expected_qty = Qty::from(item.qty);
                if actual_qty != expected_qty {
                    return Err(anyhow!(
                        "Seat {seat} {zone} quantity mismatch for '{}': expected {expected_qty}, got {actual_qty}",
                        item.name
                    ));
                }
            }
        }
        ScenarioCmd::ExpectZoneEmpty { seat, zone } => {
            let s = seat - 1;
            let total = total_in_zone(game, s, &zone);
            if total != Qty::ZERO {
                return Err(anyhow!(
                    "Seat {seat} {zone} expected empty, but had {total} objects"
                ));
            }
        }
        ScenarioCmd::ExpectAttractionDeck {
            seat,
            limited,
            legal,
        } => {
            let problem = game.attraction_deck_problem_of(seat - 1, limited);
            if problem.is_some() == legal {
                return Err(anyhow!(
                    "Seat {seat} attraction deck: expected legal={legal}, problem: {problem:?}"
                ));
            }
        }
        ScenarioCmd::ExpectNoEffectMismatch => {
            if let Some(mismatch) = game.effect_mismatches.first() {
                return Err(anyhow!("Effect mismatch: {mismatch}"));
            }
        }
        ScenarioCmd::ExpectGameOver { winner } => {
            let go = game.check_state_based_actions();
            let actual_winner = go.and_then(|g| g.winner);
            let expected_winner = winner.map(|w| w - 1);
            if actual_winner != expected_winner {
                return Err(anyhow!(
                    "Expected game over winner {expected_winner:?}, got {actual_winner:?}"
                ));
            }
        }
        ScenarioCmd::ExpectCardTapped { seat, name, tapped } => {
            let s_opt = seat.map(|s| s - 1);
            let group = game
                .battlefield
                .groups
                .iter()
                .find(|g| {
                    s_opt.is_none_or(|s| game.effective_controller(g) == s)
                        && group_has_name(game, g, &name)
                })
                .ok_or_else(|| anyhow!("Permanent '{name}' not found on battlefield"))?;
            if group.state.tapped != tapped {
                let exp = if tapped { "tapped" } else { "untapped" };
                let act = if group.state.tapped {
                    "tapped"
                } else {
                    "untapped"
                };
                return Err(anyhow!("'{name}' is {act}, expected {exp}"));
            }
        }
        ScenarioCmd::ExpectAttachedTo { item, host } => {
            let item_group = permanent_named(game, &item)?;
            let host_group = permanent_named(game, &host)?;
            if item_group.state.attached_to != Some(host_group.id) {
                return Err(anyhow!("'{item}' is not attached to '{host}'"));
            }
        }
        ScenarioCmd::ExpectAttachedToPlayer { item, seat } => {
            let host = permanent_named(game, &item)?.state.attached_to_player;
            if host != Some(seat - 1) {
                return Err(anyhow!("'{item}' is not attached to seat {seat}"));
            }
        }
        ScenarioCmd::ExpectNotAttached(item) => {
            let state = &permanent_named(game, &item)?.state;
            if state.attached_to.is_some() || state.attached_to_player.is_some() {
                return Err(anyhow!("'{item}' is attached"));
            }
        }
        ScenarioCmd::ExpectCardColor { seat, name, color } => {
            let s_opt = seat.map(|s| s - 1);
            let matching_group = game
                .battlefield
                .groups
                .iter()
                .chain(game.command.groups.iter())
                .chain(game.exile.groups.iter())
                .chain(game.stack.iter_top_to_bottom())
                .chain(
                    game.players
                        .iter()
                        .flat_map(|p| p.hand.groups.iter().chain(p.graveyard.iter_top_to_bottom())),
                )
                .find(|g| {
                    s_opt.is_none_or(|s| g.state.owner.0 == s) && group_has_name(game, g, &name)
                })
                .ok_or_else(|| anyhow!("Object '{name}' not found"))?;
            let chars = game.compute_characteristics(matching_group);
            if color == "colorless" {
                if !chars.colors.is_empty() {
                    return Err(anyhow!(
                        "'{name}' has colors {:?}, expected colorless",
                        chars.colors
                    ));
                }
            } else {
                let want = match color.as_str() {
                    "white" => mtg_ir::mana::Color::White,
                    "blue" => mtg_ir::mana::Color::Blue,
                    "black" => mtg_ir::mana::Color::Black,
                    "red" => mtg_ir::mana::Color::Red,
                    "green" => mtg_ir::mana::Color::Green,
                    other => return Err(anyhow!("Unknown color '{other}'")),
                };
                if !chars.colors.contains(&want) {
                    return Err(anyhow!(
                        "'{name}' has colors {:?}, expected {color}",
                        chars.colors
                    ));
                }
            }
        }
        ScenarioCmd::ExpectCounters {
            seat,
            name,
            counter_kind,
            count,
        } => {
            let s_opt = seat.map(|s| s - 1);
            let (pile, earlier_piles) = pile_number(&name);
            let group = game
                .battlefield
                .groups
                .iter()
                .filter(|g| {
                    s_opt.is_none_or(|s| game.effective_controller(g) == s)
                        && group_has_name(game, g, pile)
                })
                .nth(earlier_piles)
                .or_else(|| {
                    game.exile.groups.iter().find(|g| {
                        s_opt.is_none_or(|s| g.state.owner.0 == s) && group_has_name(game, g, &name)
                    })
                })
                .ok_or_else(|| anyhow!("'{name}' not found on the battlefield or in exile"))?;
            let kind = self::counter_kind(&counter_kind)?;
            let actual = group
                .state
                .counters
                .get(&kind)
                .cloned()
                .unwrap_or(Qty::ZERO);
            let expected = Qty::from(count);
            if actual != expected {
                return Err(anyhow!(
                    "'{name}' has {actual} {counter_kind} counters, expected {expected}"
                ));
            }
        }
        ScenarioCmd::ExpectDamage { seat, name, damage } => {
            let s_opt = seat.map(|s| s - 1);
            let (pile, earlier_piles) = pile_number(&name);
            let group = game
                .battlefield
                .groups
                .iter()
                .filter(|g| {
                    s_opt.is_none_or(|s| game.effective_controller(g) == s)
                        && group_has_name(game, g, pile)
                })
                .nth(earlier_piles)
                .ok_or_else(|| anyhow!("Creature '{name}' not found on battlefield"))?;
            let expected = damage as i32;
            if group.state.marked_damage != expected {
                return Err(anyhow!(
                    "'{name}' has {} damage, expected {expected}",
                    group.state.marked_damage
                ));
            }
        }
        ScenarioCmd::ExpectTopCard { seat, zone, name } => {
            let s = seat - 1;
            let top = match zone.as_str() {
                "graveyard" => game.players[s].graveyard.top(),
                _ => game.players[s].library.top(),
            };
            let matches = top.is_some_and(|g| group_has_name(game, g, &name));
            if !matches {
                return Err(anyhow!("Seat {seat} {zone} top card is not '{name}'"));
            }
        }
        ScenarioCmd::ExpectStackHas { name } => {
            let found = game
                .stack
                .iter_top_to_bottom()
                .any(|r| match &r.state.kind {
                    ObjectKind::Card(cid) => game.catalog.peek(cid).is_some_and(|def| {
                        def_has_name(def, &name) || cid.eq_ignore_ascii_case(&name)
                    }),
                    ObjectKind::Token(t) => t.name.eq_ignore_ascii_case(&name),
                    ObjectKind::Ability(ab) => ab.source_card_id.as_deref().is_some_and(|cid| {
                        game.catalog.peek(cid).is_some_and(|def| {
                            def_has_name(def, &name) || cid.eq_ignore_ascii_case(&name)
                        })
                    }),
                });
            if !found {
                return Err(anyhow!("The stack does not have '{name}'"));
            }
        }
        ScenarioCmd::ExpectCanCast { seat, name } => {
            let s = seat - 1;
            let gid = find_card_in_hand(game, s, &name)
                .or_else(|| find_card_in_exile(game, s, &name))
                .or_else(|| find_card_in_graveyard(game, s, &name))
                .or_else(|| find_card_on_library_top(game, s, &name))
                .or_else(|| find_card_in_command_zone(game, s, &name))
                .ok_or_else(|| anyhow!("Spell '{name}' not found in seat {seat} hand or exile"))?;
            if !game
                .legal_priority_actions(s)
                .contains(&PriorityAction::CastSpell { group_id: gid })
            {
                return Err(anyhow!("Seat {seat} cannot cast '{name}', expected it can"));
            }
        }
        ScenarioCmd::ExpectMostX { seat, x } => {
            let Some(DecisionRequest::ChooseX { seat: asked, .. }) = &game.pending_request else {
                return Err(anyhow!("No choice of X is pending"));
            };
            if *asked != seat - 1 {
                return Err(anyhow!(
                    "Seat {} chooses X, expected seat {seat}",
                    asked + 1
                ));
            }
            let most = game.max_affordable_x();
            if most != Some(x) {
                return Err(anyhow!(
                    "The most X seat {seat} can pay is {most:?}, expected {x}"
                ));
            }
        }
        ScenarioCmd::ExpectActivation {
            seat,
            name,
            ability_index,
            can,
        } => {
            let s = seat - 1;
            let gid = find_card_on_battlefield(game, s, &name)
                .or_else(|| {
                    game.players[s]
                        .graveyard
                        .iter_top_to_bottom()
                        .find(|g| group_has_name(game, g, &name))
                        .map(|g| g.id)
                })
                .or_else(|| {
                    game.players[s]
                        .hand
                        .groups
                        .iter()
                        .find(|g| group_has_name(game, g, &name))
                        .map(|g| g.id)
                })
                .or_else(|| {
                    (!can).then(|| {
                        game.battlefield
                            .groups
                            .iter()
                            .find(|g| group_has_name(game, g, &name))
                            .map(|g| g.id)
                    })?
                })
                .ok_or_else(|| {
                    anyhow!("'{name}' is not on seat {seat} battlefield, in its graveyard or in its hand")
                })?;
            let possible = game.legal_priority_actions(s).iter().any(|a| {
                matches!(a, PriorityAction::ActivateAbility { group_id, ability_index: i, .. }
                    if *group_id == gid && ability_index.is_none_or(|n| *i == n))
            });
            if possible != can {
                return Err(anyhow!(
                    "Seat {seat} {} activate '{name}', expected it {}",
                    if possible { "can" } else { "cannot" },
                    if can { "can" } else { "cannot" }
                ));
            }
        }
        ScenarioCmd::ExpectCannotBlock { seat, name } => {
            let s = seat - 1;
            let group = game
                .battlefield
                .groups
                .iter()
                .find(|g| game.effective_controller(g) == s && group_has_name(game, g, &name))
                .ok_or_else(|| anyhow!("Creature '{name}' not found on seat {seat} battlefield"))?;
            match &game.pending_request {
                Some(DecisionRequest::DeclareBlockers {
                    seat: asked,
                    legal_blockers,
                    ..
                }) if *asked == s => {
                    if legal_blockers.contains(&group.id) {
                        return Err(anyhow!(
                            "Seat {seat} can block with '{name}', expected it cannot"
                        ));
                    }
                }
                _ => {
                    return Err(anyhow!(
                        "Seat {seat} is not asked to declare blockers, so nothing shows that '{name}' cannot block"
                    ));
                }
            }
        }
        ScenarioCmd::ExpectStep(name) => {
            let (_, wanted) = parse_step(&name)?;
            if game.step != wanted {
                return Err(anyhow!(
                    "The game is in {:?}, expected {wanted:?}",
                    game.step
                ));
            }
        }
        ScenarioCmd::ExpectDecider { seat, for_seat } => {
            let asked = game
                .pending_request
                .as_ref()
                .and_then(|r| r.seat())
                .ok_or_else(|| anyhow!("No decision request is pending"))?;
            let decider = game.deciding_seat(asked);
            if asked != for_seat - 1 || decider != seat - 1 {
                return Err(anyhow!(
                    "Seat {} decides for seat {}, expected seat {seat} for seat {for_seat}",
                    decider + 1,
                    asked + 1
                ));
            }
        }
        ScenarioCmd::ExpectDecisionKind { seat, kind } => {
            let s = seat - 1;
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let req = game
                .pending_request
                .as_ref()
                .ok_or_else(|| anyhow!("No decision request is pending"))?;
            if req.seat() != Some(s) {
                return Err(anyhow!(
                    "Pending decision request is for seat {:?}, expected seat {seat}",
                    req.seat().map(|x| x + 1)
                ));
            }
            let matches_kind = matches!(
                (kind.to_lowercase().as_str(), req),
                (
                    "target" | "targets" | "choosetargets" | "choose targets",
                    DecisionRequest::ChooseTargets { .. },
                ) | (
                    "attack" | "declareattackers" | "declare attackers",
                    DecisionRequest::DeclareAttackers { .. },
                ) | (
                    "block" | "declareblockers" | "declare blockers",
                    DecisionRequest::DeclareBlockers { .. },
                ) | (
                    "pay" | "paymana" | "pay mana",
                    DecisionRequest::PayMana { .. }
                ) | (
                    "optional" | "chooseoptional" | "choose optional",
                    DecisionRequest::ChooseOptional { .. },
                ) | (
                    "division" | "choosedivision" | "divide",
                    DecisionRequest::ChooseDivision { .. },
                ) | (
                    "priority" | "pass priority",
                    DecisionRequest::Priority { .. },
                ) | ("discard", DecisionRequest::DiscardToHandSize { .. })
                    | (
                        "sacrifice" | "choosesacrifice" | "choose sacrifice",
                        DecisionRequest::ChooseSacrifice { .. },
                    )
                    | (
                        "color" | "choosecolor" | "choose color",
                        DecisionRequest::ChooseColorChoice { .. },
                    )
                    | (
                        "order triggers" | "ordertriggers",
                        DecisionRequest::OrderTriggers { .. },
                    )
                    | (
                        "command zone" | "choosecommandzone",
                        DecisionRequest::ChooseCommandZone { .. },
                    )
                    | (
                        "separate piles" | "separatepiles",
                        DecisionRequest::SeparatePiles { .. },
                    )
                    | (
                        "sector" | "choosesector" | "choose sector",
                        DecisionRequest::ChooseSector { .. },
                    )
                    | (
                        "party" | "chooseparty" | "choose party",
                        DecisionRequest::ChooseParty { .. },
                    )
                    | (
                        "door" | "choose door" | "choose a door",
                        DecisionRequest::ChooseDoor { .. },
                    )
                    | (
                        "face" | "choose face" | "choose a face" | "choosefaces",
                        DecisionRequest::ChooseFace { .. },
                    )
                    | (
                        "choose a pile" | "choosepile" | "choose pile",
                        DecisionRequest::ChoosePile { .. },
                    )
                    | ("x" | "choose x", DecisionRequest::ChooseX { .. })
                    | (
                        "modes" | "choosemodes" | "choose modes",
                        DecisionRequest::ChooseModes { .. },
                    )
                    | (
                        "legend" | "chooselegend" | "keep legend",
                        DecisionRequest::ChooseLegend { .. },
                    )
                    | (
                        "pay unless cost" | "payunless" | "pay unless",
                        DecisionRequest::PayUnless { .. },
                    )
                    | (
                        "replacement" | "choose replacement",
                        DecisionRequest::ChooseReplacement { .. },
                    )
                    | (
                        "option"
                            | "choose option"
                            | "chooseoption"
                            | "choose a value"
                            | "card name"
                            | "creature type",
                        DecisionRequest::ChooseNamed { .. },
                    )
                    | (
                        "cards" | "choose cards" | "choose graveyard cards",
                        DecisionRequest::ChooseGraveyardCards { .. },
                    )
                    | (
                        "attachment" | "chooseattachment" | "enchant",
                        DecisionRequest::ChooseAttachment { .. },
                    )
                    | (
                        "attack target" | "chooseattacktarget",
                        DecisionRequest::ChooseAttackTarget { .. },
                    )
                    | ("order", DecisionRequest::OrderLibraryCards { .. })
                    | (
                        "arrange library" | "scry" | "surveil" | "fateseal" | "clash" | "explore",
                        DecisionRequest::ArrangeLibraryTop { .. },
                    )
                    | ("choose behold", DecisionRequest::ChooseBehold { .. })
                    | ("hand cards", DecisionRequest::ChooseHandCards { .. })
                    | ("proliferate", DecisionRequest::ChooseProliferate { .. })
                    | ("choose permanent", DecisionRequest::ChoosePermanent { .. })
                    | ("vote", DecisionRequest::ChooseVote { .. })
                    | (
                        "choose option" | "villainous choice" | "forage" | "endure" | "discover",
                        DecisionRequest::ChooseEffectOption { .. },
                    )
                    | ("time travel", DecisionRequest::ChooseTimeTravel { .. })
                    | ("waterbend", DecisionRequest::ChooseWaterbend { .. })
                    | ("team up", DecisionRequest::ChooseCrew { .. })
                    | (
                        "optional costs",
                        DecisionRequest::ChooseOptionalCosts { .. }
                    )
                    | (
                        "collect evidence",
                        DecisionRequest::ChooseGraveyardCards { .. }
                    )
                    | ("exert", DecisionRequest::ChooseExert { .. })
                    | ("choose a player", DecisionRequest::ChoosePlayer { .. })
                    | (
                        "choose library cards" | "search library" | "look at top",
                        DecisionRequest::ChooseLibraryCards { .. },
                    )
                    | ("dungeon", DecisionRequest::ChooseDungeon { .. })
                    | ("room", DecisionRequest::ChooseRoom { .. })
                    | ("mulligan", DecisionRequest::Mulligan { .. })
                    | (
                        "accept the shortcut" | "shortcut" | "answer the shortcut",
                        DecisionRequest::ShortcutProposal { .. },
                    )
                    | (
                        "call coin flip" | "callcoinflip",
                        DecisionRequest::CallCoinFlip { .. },
                    )
                    | (
                        "modify die roll" | "modifydieroll",
                        DecisionRequest::ModifyDieRoll { .. },
                    )
                    | (
                        "ignore die roll" | "ignoredieroll",
                        DecisionRequest::IgnoreDieRoll { .. },
                    )
                    | (
                        "choose stored die rolls" | "choosestoreddierolls",
                        DecisionRequest::ChooseStoredDieRolls { .. },
                    )
            );
            if !matches_kind {
                return Err(anyhow!(
                    "Pending decision request is {req:?}, expected '{kind}' for seat {seat}"
                ));
            }
        }
        ScenarioCmd::ExpectPowerToughnessAnySeat {
            name,
            power,
            toughness,
        } => {
            let group = permanent_named(game, &name)?;
            let chars = game.compute_characteristics(group);
            if (chars.power, chars.toughness) != (Some(power), Some(toughness)) {
                return Err(anyhow!(
                    "'{name}' is {:?}/{:?}, expected {power}/{toughness}",
                    chars.power,
                    chars.toughness
                ));
            }
        }
    }
    Ok(())
}

fn targets_in_their_slots(game: &Game, chosen: Vec<TargetChoice>) -> Vec<TargetChoice> {
    let Some(DecisionRequest::ChooseTargets {
        targets,
        legal_choices,
        ..
    }) = &game.pending_request
    else {
        return chosen;
    };
    let mut slots = Vec::new();
    for choice in &chosen {
        let next = (slots.len()..targets.len())
            .find(|&slot| legal_choices[slot].contains(choice) || !targets[slot].up_to);
        slots.resize(next.unwrap_or(slots.len()), TargetChoice::Skipped);
        slots.push(*choice);
    }
    slots
}

fn resolve_target_arg(game: &Game, target: &TargetArg) -> Result<TargetChoice> {
    match target {
        TargetArg::Player(seat) => Ok(TargetChoice::Player(PlayerId(seat - 1))),
        TargetArg::Object { seat, name } if name.to_lowercase().starts_with("ability of ") => {
            let source = &name["ability of ".len()..];
            game.stack
                .iter_top_to_bottom()
                .find(|r| {
                    r.state.controller.0 == seat - 1
                        && matches!(&r.state.kind, ObjectKind::Ability(ab)
                        if ab.source_card_id.as_ref().is_some_and(|cid| {
                            game.catalog.peek(cid).is_some_and(|def| def_has_name(def, source))
                        }))
                })
                .map(|r| TargetChoice::Object(r.id))
                .ok_or_else(|| {
                    anyhow!("Ability of '{source}' not found on the stack of seat {seat}")
                })
        }
        TargetArg::Object { seat, name } => find_target_object(game, seat - 1, name)
            .map(TargetChoice::Object)
            .ok_or_else(|| anyhow!("Target object '{name}' not found for seat {seat}")),
    }
}

fn counter_kind(name: &str) -> Result<CounterKind> {
    CounterKind::from_name(name).ok_or_else(|| anyhow!("Unknown counter kind '{name}'"))
}

pub(crate) fn parse_mana_color(s: &str) -> Result<ManaColor> {
    match s.to_lowercase().as_str() {
        "white" | "w" => Ok(ManaColor::White),
        "blue" | "u" => Ok(ManaColor::Blue),
        "black" | "b" => Ok(ManaColor::Black),
        "red" | "r" => Ok(ManaColor::Red),
        "green" | "g" => Ok(ManaColor::Green),
        "colorless" | "c" => Ok(ManaColor::Colorless),
        _ => Err(anyhow!("Invalid mana color: '{s}'")),
    }
}

fn parse_step(s: &str) -> Result<(Phase, Step)> {
    match s.to_lowercase().as_str() {
        "untap" => Ok((Phase::Beginning, Step::Untap)),
        "upkeep" => Ok((Phase::Beginning, Step::Upkeep)),
        "draw" => Ok((Phase::Beginning, Step::Draw)),
        "main1" | "precombatmain" => Ok((Phase::PreCombatMain, Step::PreCombatMain)),
        "beginningofcombat" => Ok((Phase::Combat, Step::BeginningOfCombat)),
        "declareattackers" => Ok((Phase::Combat, Step::DeclareAttackers)),
        "declareblockers" => Ok((Phase::Combat, Step::DeclareBlockers)),
        "firststrikecombatdamage" => Ok((Phase::Combat, Step::FirstStrikeCombatDamage)),
        "combatdamage" => Ok((Phase::Combat, Step::CombatDamage)),
        "endofcombat" => Ok((Phase::Combat, Step::EndOfCombat)),
        "main2" | "postcombatmain" => Ok((Phase::PostCombatMain, Step::PostCombatMain)),
        "end" | "endstep" => Ok((Phase::Ending, Step::EndStep)),
        "cleanup" => Ok((Phase::Ending, Step::Cleanup)),
        _ => Err(anyhow!("Invalid step: '{s}'")),
    }
}

fn is_offered_activation(game: &Game, id: GroupId) -> bool {
    let Some(DecisionRequest::Priority { actions, .. }) = &game.pending_request else {
        return false;
    };
    actions.iter().any(
        |action| matches!(action, PriorityAction::ActivateAbility { group_id, .. } if *group_id == id),
    )
}

pub fn find_card_in_hand(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    for g in &game.players[seat].hand.groups {
        if let ObjectKind::Card(ref cid) = g.state.kind
            && let Some(def) = game.catalog.peek(cid)
            && (def_has_name(def, name)
                || cid.eq_ignore_ascii_case(name)
                || def.faces.iter().any(|f| f.name.eq_ignore_ascii_case(name)))
        {
            return Some(g.id);
        }
    }
    None
}

pub fn find_card_in_exile(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    for g in &game.exile.groups {
        if (g.state.owner.0 == seat || g.state.may_cast_by == Some(seat))
            && let ObjectKind::Card(ref cid) = g.state.kind
            && let Some(def) = game.catalog.peek(cid)
            && (def_has_name(def, name)
                || cid.eq_ignore_ascii_case(name)
                || def.faces.iter().any(|f| f.name.eq_ignore_ascii_case(name)))
        {
            return Some(g.id);
        }
    }
    None
}

pub fn find_card_on_library_top(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    let g = game.players[seat].library.top()?;
    if let ObjectKind::Card(ref cid) = g.state.kind
        && let Some(def) = game.catalog.peek(cid)
        && def_has_name(def, name)
    {
        return Some(g.id);
    }
    None
}
pub fn find_card_in_command_zone(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    game.command.groups.iter().find_map(|g| {
        if g.state.owner.0 == seat
            && let ObjectKind::Card(ref cid) = g.state.kind
            && let Some(def) = game.catalog.peek(cid)
            && (def_has_name(def, name) || cid.eq_ignore_ascii_case(name))
        {
            Some(g.id)
        } else {
            None
        }
    })
}

fn cards_in_graveyard<'a>(
    game: &'a Game,
    seat: usize,
    name: &'a str,
) -> impl Iterator<Item = GroupId> + 'a {
    game.players[seat]
        .graveyard
        .iter_top_to_bottom()
        .filter(move |group| {
            let ObjectKind::Card(ref cid) = group.state.kind else {
                return false;
            };
            game.catalog.peek(cid).is_some_and(|def| {
                def_has_name(def, name)
                    || cid.eq_ignore_ascii_case(name)
                    || def.faces.iter().any(|f| f.name.eq_ignore_ascii_case(name))
            })
        })
        .map(|group| group.id)
}

pub fn find_card_in_graveyard(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    cards_in_graveyard(game, seat, name).next()
}

fn damage_request(game: &mut Game) -> Result<(usize, Vec<mtg_core::combat::DamageChoice>)> {
    for _ in 0..100 {
        match game.advance() {
            DecisionRequest::AssignCombatDamage { seat, choices, .. } => {
                return Ok((seat, choices));
            }
            DecisionRequest::Priority { .. } => game.submit(Decision::PassPriority)?,
            other => return Err(anyhow!("Expected a damage division, got {other:?}")),
        }
    }
    Err(anyhow!("No creature has damage to divide"))
}

fn take_copies(split: &mut [CopyDamage], same_name: usize, share: &Qty) -> Vec<CopyDamage> {
    if same_name <= 1 {
        return split.to_vec();
    }
    let mut left = share.clone();
    let mut taken = Vec::new();
    for part in split.iter_mut() {
        let copies = part.copies.clone().min(left.clone());
        if copies.is_positive() {
            left = &left - &copies;
            part.copies = &part.copies - &copies;
            taken.push(CopyDamage {
                copies,
                each: part.each,
            });
        }
    }
    taken
}

pub fn group_name(game: &Game, id: GroupId) -> Option<String> {
    let g = game.battlefield.find(id)?;
    match &g.state.kind {
        ObjectKind::Card(cid) => game
            .catalog
            .peek(cid)
            .map(|def| def.active_name(&g.state).to_string()),
        ObjectKind::Token(t) => Some(token_face(t, g.state.current_face).name.clone()),
        ObjectKind::Ability(ab) => ab
            .source_card_id
            .as_ref()
            .and_then(|cid| game.catalog.peek(cid))
            .map(|def| def.face.name.clone()),
    }
}

fn face_up_action(
    game: &Game,
    gid: GroupId,
    wanted: Option<&str>,
) -> Option<mtg_core::decision::SpecialActionKind> {
    use mtg_core::decision::SpecialActionKind;
    let costs = game.turn_up_costs(gid);
    let Some(DecisionRequest::Priority { actions, .. }) = &game.pending_request else {
        return None;
    };
    actions.iter().find_map(|action| match action {
        PriorityAction::Special {
            group_id,
            action: SpecialActionKind::TurnFaceUp { cost },
        } if *group_id == gid
            && wanted.is_none_or(|text| {
                costs
                    .get(*cost)
                    .is_some_and(|paid| {
                        paid.costs.iter().any(|cost| {
                            matches!(cost, mtg_ir::cost::Cost::Mana(mana) if mana.to_string() == text)
                        })
                    })
            }) =>
        {
            Some(SpecialActionKind::TurnFaceUp { cost: *cost })
        }
        _ => None,
    })
}

fn plot_action(
    game: &Game,
    seat: usize,
    name: &str,
) -> Option<(GroupId, mtg_core::decision::SpecialActionKind)> {
    use mtg_core::decision::SpecialActionKind;
    special_action(game, seat, name, |action| {
        matches!(action, SpecialActionKind::Plot { .. })
    })
}

fn foretell_action(
    game: &Game,
    seat: usize,
    name: &str,
) -> Option<(GroupId, mtg_core::decision::SpecialActionKind)> {
    use mtg_core::decision::SpecialActionKind;
    special_action(game, seat, name, |action| {
        matches!(action, SpecialActionKind::Foretell)
    })
}

fn suspend_action(
    game: &Game,
    seat: usize,
    name: &str,
) -> Option<(GroupId, mtg_core::decision::SpecialActionKind)> {
    use mtg_core::decision::SpecialActionKind;
    special_action(game, seat, name, |action| {
        matches!(action, SpecialActionKind::Suspend { .. })
    })
}

fn special_action(
    game: &Game,
    seat: usize,
    name: &str,
    is_meant: impl Fn(&mtg_core::decision::SpecialActionKind) -> bool,
) -> Option<(GroupId, mtg_core::decision::SpecialActionKind)> {
    let cards = [
        find_card_in_hand(game, seat, name),
        find_card_on_library_top(game, seat, name),
    ];
    let Some(DecisionRequest::Priority { actions, .. }) = &game.pending_request else {
        return None;
    };
    actions.iter().find_map(|action| match action {
        PriorityAction::Special { group_id, action }
            if cards.contains(&Some(*group_id)) && is_meant(action) =>
        {
            Some((*group_id, *action))
        }
        _ => None,
    })
}

fn pile_number(name: &str) -> (&str, usize) {
    name.rsplit_once(" #")
        .and_then(|(name, number)| Some((name, number.parse::<usize>().ok()?.checked_sub(1)?)))
        .unwrap_or((name, 0))
}

pub fn find_card_on_battlefield(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    let (name, earlier_piles) = pile_number(name);
    let is_named = |g: &mtg_core::Group| match &g.state.kind {
        ObjectKind::Card(_) if g.state.melded.is_some() => group_has_name(game, g, name),
        ObjectKind::Card(cid) => game.catalog.peek(cid).is_some_and(|def| {
            def.active_name(&g.state).eq_ignore_ascii_case(name)
                || (def.layout == mtg_ir::CardLayout::Split && def.name.eq_ignore_ascii_case(name))
                || cid.eq_ignore_ascii_case(name)
        }),
        ObjectKind::Token(_) => group_has_name(game, g, name),
        ObjectKind::Ability(ab) => ab.source_card_id.as_ref().is_some_and(|cid| {
            game.catalog.peek(cid).is_some_and(|def| {
                def.active_name(&g.state).eq_ignore_ascii_case(name)
                    || cid.eq_ignore_ascii_case(name)
            })
        }),
    };
    game.battlefield
        .groups
        .iter()
        .filter(|g| game.effective_controller(g) == seat && is_named(g))
        .nth(earlier_piles)
        .map(|g| g.id)
}

fn find_target_object(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    let candidates = [
        find_card_on_battlefield(game, seat, name),
        find_card_on_stack(game, seat, name),
        find_card_in_graveyard(game, seat, name),
    ];
    if let Some(DecisionRequest::ChooseTargets { legal_choices, .. }) = &game.pending_request {
        for gid in candidates.iter().flatten() {
            if legal_choices
                .iter()
                .any(|set| set.contains(&TargetChoice::Object(*gid)))
            {
                return Some(*gid);
            }
        }
    }
    candidates.into_iter().flatten().next()
}

pub fn find_card_on_stack(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    let is_ability =
        |run: &&mtg_core::object::Group| matches!(run.state.kind, ObjectKind::Ability(_));
    let (abilities, spells): (Vec<_>, Vec<_>) =
        game.stack.iter_top_to_bottom().partition(is_ability);
    for r in spells.into_iter().chain(abilities) {
        if r.state.controller.0 == seat {
            match &r.state.kind {
                ObjectKind::Card(cid) => {
                    if let Some(def) = game.catalog.peek(cid)
                        && (def_has_name(def, name) || cid.eq_ignore_ascii_case(name))
                    {
                        return Some(r.id);
                    }
                }
                ObjectKind::Token(t) => {
                    if t.name.eq_ignore_ascii_case(name) {
                        return Some(r.id);
                    }
                }
                ObjectKind::Ability(ab) => {
                    if let Some(ref cid) = ab.source_card_id
                        && let Some(def) = game.catalog.peek(cid)
                        && (def_has_name(def, name) || cid.eq_ignore_ascii_case(name))
                    {
                        return Some(r.id);
                    }
                }
            }
        }
    }
    None
}

fn permanent_named<'a>(game: &'a Game, name: &str) -> Result<&'a mtg_core::object::Group> {
    let (name, earlier_piles) = pile_number(name);
    game.battlefield
        .groups
        .iter()
        .filter(|g| group_has_name(game, g, name))
        .nth(earlier_piles)
        .ok_or_else(|| anyhow!("Permanent '{name}' not found on battlefield"))
}

pub fn group_has_name(game: &Game, group: &mtg_core::Group, name: &str) -> bool {
    if game.battlefield.find(group.id).is_some() {
        let chars = game.compute_characteristics(group);
        if chars.name.eq_ignore_ascii_case(name) {
            return true;
        }
        if chars.all_creature_names
            && let Some(def) = game.catalog.peek(&name.to_lowercase().replace(' ', "-"))
        {
            let face = &def.face;
            if face.card_types.contains(&mtg_ir::CardType::Creature)
                && !face.supertypes.contains(&mtg_ir::SuperType::Legendary)
            {
                return true;
            }
        }
    }
    match &group.state.kind {
        ObjectKind::Card(_) if group.state.melded.is_some() => group
            .state
            .melded
            .as_ref()
            .and_then(|m| game.catalog.peek(&m.result))
            .is_some_and(|def| def.name.eq_ignore_ascii_case(name)),
        ObjectKind::Card(cid) => game.catalog.peek(cid).is_some_and(|def| {
            def.active_name(&group.state).eq_ignore_ascii_case(name)
                || (def.layout == mtg_ir::CardLayout::Split && def.name.eq_ignore_ascii_case(name))
                || cid.eq_ignore_ascii_case(name)
        }),
        ObjectKind::Token(t) => {
            token_face(t, group.state.current_face)
                .name
                .eq_ignore_ascii_case(name)
                || t.room
                    .as_deref()
                    .and_then(|id| game.catalog.peek(id))
                    .is_some_and(|def| def.name.eq_ignore_ascii_case(name))
        }
        ObjectKind::Ability(ab) => ab.source_card_id.as_deref().is_some_and(|cid| {
            game.catalog
                .peek(cid)
                .is_some_and(|def| def_has_name(def, name) || cid.eq_ignore_ascii_case(name))
        }),
    }
}

pub fn count_in_zone(game: &Game, seat: usize, zone: &str, name: &str) -> Qty {
    let mut count = Qty::ZERO;
    match zone {
        "battlefield" => {
            for g in &game.battlefield.groups {
                if game.effective_controller(g) == seat {
                    match &g.state.kind {
                        ObjectKind::Card(_) if g.state.melded.is_some() => {
                            if group_has_name(game, g, name) {
                                count += &g.qty;
                            }
                        }
                        ObjectKind::Card(cid) => {
                            if let Some(def) = game.catalog.peek(cid)
                                && (def.active_name(&g.state).eq_ignore_ascii_case(name)
                                    || cid.eq_ignore_ascii_case(name))
                            {
                                count += &g.qty;
                            }
                        }
                        ObjectKind::Token(_) => {
                            if group_has_name(game, g, name) {
                                count += &g.qty;
                            }
                        }
                        ObjectKind::Ability(ab) => {
                            if let Some(ref cid) = ab.source_card_id
                                && let Some(def) = game.catalog.peek(cid)
                                && (def_has_name(def, name) || cid.eq_ignore_ascii_case(name))
                            {
                                count += &g.qty;
                            }
                        }
                    }
                }
            }
        }
        "hand" => {
            for g in &game.players[seat].hand.groups {
                if let ObjectKind::Card(ref cid) = g.state.kind
                    && let Some(def) = game.catalog.peek(cid)
                    && (def_has_name(def, name) || cid.eq_ignore_ascii_case(name))
                {
                    count += &g.qty;
                }
            }
        }
        "graveyard" => {
            for g in game.players[seat].graveyard.iter_top_to_bottom() {
                if let ObjectKind::Card(ref cid) = g.state.kind
                    && let Some(def) = game.catalog.peek(cid)
                    && (public_card_has_name(def, &g.state, name) || cid.eq_ignore_ascii_case(name))
                {
                    count += &g.qty;
                }
            }
        }
        "library" => {
            for g in game.players[seat].library.iter_top_to_bottom() {
                if let ObjectKind::Card(ref cid) = g.state.kind
                    && let Some(def) = game.catalog.peek(cid)
                    && (def_has_name(def, name) || cid.eq_ignore_ascii_case(name))
                {
                    count += &g.qty;
                }
            }
        }
        "suspended" => {
            for g in suspended_in_view(game, seat) {
                if game.group_name(g.id).eq_ignore_ascii_case(name) {
                    count += &g.qty;
                }
            }
        }
        "phased-out" => {
            for p in &game.phased_out {
                if p.seat == seat && game.group_name(p.group.id).eq_ignore_ascii_case(name) {
                    count += &p.group.qty;
                }
            }
        }
        "stack" => {
            for g in game.stack.iter_top_to_bottom() {
                if g.state.controller.0 == seat
                    && let ObjectKind::Card(ref cid) = g.state.kind
                    && let Some(def) = game.catalog.peek(cid)
                    && (def_has_name(def, name) || cid.eq_ignore_ascii_case(name))
                {
                    count += &g.qty;
                }
            }
        }
        "attractions" => {
            for st in &game.attraction_decks[seat] {
                if let ObjectKind::Card(ref cid) = st.kind
                    && let Some(def) = game.catalog.peek(cid)
                    && (def_has_name(def, name) || cid.eq_ignore_ascii_case(name))
                {
                    count += &Qty::ONE;
                }
            }
        }
        "command" => {
            for g in &game.command.groups {
                if g.state.owner.0 == seat
                    && let ObjectKind::Card(ref cid) = g.state.kind
                    && let Some(def) = game.catalog.peek(cid)
                    && (def_has_name(def, name) || cid.eq_ignore_ascii_case(name))
                {
                    count += &g.qty;
                }
            }
        }
        "exile" => {
            for g in &game.exile.groups {
                if g.state.owner.0 == seat
                    && let ObjectKind::Card(ref cid) = g.state.kind
                    && let Some(def) = game.catalog.peek(cid)
                    && (public_card_has_name(def, &g.state, name) || cid.eq_ignore_ascii_case(name))
                {
                    count += &g.qty;
                }
            }
        }
        _ => {}
    }
    count
}

fn suspended_in_view(game: &Game, seat: usize) -> Vec<&mtg_core::object::Group> {
    let listed = &game.seat_view(seat).players[seat].suspended;
    game.exile
        .groups
        .iter()
        .filter(|g| listed.contains(&g.id))
        .collect()
}

pub fn total_in_zone(game: &Game, seat: usize, zone: &str) -> Qty {
    match zone {
        "battlefield" => {
            let mut total = Qty::ZERO;
            for g in &game.battlefield.groups {
                if game.effective_controller(g) == seat {
                    total += &g.qty;
                }
            }
            total
        }
        "hand" => game.players[seat].hand.total_count(),
        "graveyard" => game.players[seat].graveyard.total_count(),
        "library" => game.players[seat].library.total_count(),
        "attractions" => Qty::from(game.attraction_decks[seat].len() as i64),
        "command" => game
            .command
            .groups
            .iter()
            .filter(|g| g.state.owner.0 == seat)
            .fold(Qty::ZERO, |sum, g| &sum + &g.qty),
        "suspended" => suspended_in_view(game, seat)
            .iter()
            .fold(Qty::ZERO, |sum, g| &sum + &g.qty),
        "phased-out" => game
            .phased_out
            .iter()
            .filter(|p| p.seat == seat)
            .fold(Qty::ZERO, |sum, p| &sum + &p.group.qty),
        "stack" => game
            .stack
            .iter_top_to_bottom()
            .filter(|g| g.state.controller.0 == seat)
            .fold(Qty::ZERO, |sum, g| &sum + &g.qty),
        "exile" => {
            let mut total = Qty::ZERO;
            for g in &game.exile.groups {
                if g.state.owner.0 == seat {
                    total += &g.qty;
                }
            }
            total
        }
        _ => Qty::ZERO,
    }
}

fn public_card_has_name(def: &CardDef, state: &mtg_core::ObjectState, name: &str) -> bool {
    use mtg_ir::layout::CardLayout;
    match def.layout {
        CardLayout::Transform | CardLayout::ModalDfc | CardLayout::Reversible => {
            def.name.eq_ignore_ascii_case(name) || def.active_name(state).eq_ignore_ascii_case(name)
        }
        _ => def_has_name(def, name),
    }
}

pub fn def_has_name(def: &CardDef, name: &str) -> bool {
    def.face.name.eq_ignore_ascii_case(name)
        || def.name.eq_ignore_ascii_case(name)
        || def.faces.iter().any(|f| f.name.eq_ignore_ascii_case(name))
}

pub fn dump_board_state(game: &Game) -> String {
    let mut out = String::new();
    for (i, p) in game.players.iter().enumerate() {
        let seat = i + 1;
        out.push_str(&format!("Seat {} ({} life):\n", seat, p.life));
        let bf_groups: Vec<_> = game
            .battlefield
            .groups
            .iter()
            .filter(|g| game.effective_controller(g) == i)
            .collect();
        if bf_groups.is_empty() {
            out.push_str("  Battlefield: (empty)\n");
        } else {
            out.push_str("  Battlefield:\n");
            for g in bf_groups {
                let name = group_name(game, g.id).unwrap_or_else(|| "Unknown".to_string());
                let tapped = if g.state.tapped { " [tapped]" } else { "" };
                let sick = if g.state.summoning_sick {
                    " [sick]"
                } else {
                    ""
                };
                let chars = game.compute_characteristics(g);
                let pt = match (chars.power, chars.toughness) {
                    (Some(p), Some(t)) => format!(" ({p}/{t})"),
                    _ => String::new(),
                };
                let counters = if g.state.counters.is_empty() {
                    String::new()
                } else {
                    let c_str = g
                        .state
                        .counters
                        .iter()
                        .map(|(k, v)| format!("{k:?}: {v}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!(" counters: {{{c_str}}}")
                };
                out.push_str(&format!(
                    "    - {} x{}{}{}{}{}\n",
                    name, g.qty, pt, tapped, sick, counters
                ));
            }
        }

        if p.hand.groups.is_empty() {
            out.push_str("  Hand: (empty)\n");
        } else {
            let names: Vec<_> = p
                .hand
                .groups
                .iter()
                .map(|g| {
                    let name = match &g.state.kind {
                        ObjectKind::Card(cid) => game
                            .catalog
                            .peek(cid)
                            .map(|d| d.face.name.clone())
                            .unwrap_or_else(|| cid.clone()),
                        _ => "Object".to_string(),
                    };
                    format!("{} x{}", name, g.qty)
                })
                .collect();
            out.push_str(&format!("  Hand: {}\n", names.join(", ")));
        }

        if p.graveyard.is_empty() {
            out.push_str("  Graveyard: (empty)\n");
        } else {
            let names: Vec<_> = p
                .graveyard
                .iter_top_to_bottom()
                .map(|r| {
                    let name = match &r.state.kind {
                        ObjectKind::Card(cid) => game
                            .catalog
                            .peek(cid)
                            .map(|d| d.face.name.clone())
                            .unwrap_or_else(|| cid.clone()),
                        _ => "Object".to_string(),
                    };
                    format!("{} x{}", name, r.qty)
                })
                .collect();
            out.push_str(&format!("  Graveyard: {}\n", names.join(", ")));
        }

        let ex_groups: Vec<_> = game
            .exile
            .groups
            .iter()
            .filter(|g| g.state.owner.0 == i)
            .collect();
        if !ex_groups.is_empty() {
            let names: Vec<_> = ex_groups
                .iter()
                .map(|g| {
                    let name = match &g.state.kind {
                        ObjectKind::Card(cid) => game
                            .catalog
                            .peek(cid)
                            .map(|d| d.face.name.clone())
                            .unwrap_or_else(|| cid.clone()),
                        _ => "Object".to_string(),
                    };
                    format!("{} x{}", name, g.qty)
                })
                .collect();
            out.push_str(&format!("  Exile: {}\n", names.join(", ")));
        }
    }

    if game.stack.is_empty() {
        out.push_str("Stack: (empty)\n");
    } else {
        out.push_str("Stack:\n");
        for r in game.stack.iter_top_to_bottom() {
            let name = match &r.state.kind {
                ObjectKind::Card(cid) => game
                    .catalog
                    .peek(cid)
                    .map(|d| d.face.name.clone())
                    .unwrap_or_else(|| cid.clone()),
                ObjectKind::Token(t) => t.name.clone(),
                ObjectKind::Ability(_) => {
                    format!("Ability of {}", game.public_object_name(&r.state))
                }
            };
            out.push_str(&format!(
                "  - {} x{} (controller seat {})\n",
                name,
                r.qty,
                r.state.controller.0 + 1
            ));
        }
    }
    out
}

pub fn format_side_by_side(expected: &str, actual: &str) -> String {
    let col_width = 45;
    let mut out = String::new();
    out.push_str(&format!(
        "{:<width$} | {}\n",
        "EXPECTED",
        "ACTUAL",
        width = col_width
    ));
    out.push_str(&format!(
        "{:-<width$}-+-{:-<width$}\n",
        "",
        "",
        width = col_width
    ));
    let exp_lines: Vec<&str> = expected.lines().collect();
    let act_lines: Vec<&str> = actual.lines().collect();
    let max_lines = exp_lines.len().max(act_lines.len());
    for i in 0..max_lines {
        let exp = exp_lines.get(i).copied().unwrap_or("");
        let act = act_lines.get(i).copied().unwrap_or("");
        out.push_str(&format!("{:<width$} | {}\n", exp, act, width = col_width));
    }
    out
}

fn token_face(token: &mtg_core::TokenDef, current_face: usize) -> &mtg_core::TokenDef {
    match (&token.back, current_face) {
        (Some(back), 1) => back,
        _ => token,
    }
}

fn is_cast_for(wanted: KeywordId, found: Option<KeywordId>) -> bool {
    found == Some(wanted) || wanted == KeywordId::Flashback && found.is_some()
}

fn keyword_of_last_cast(game: &Game) -> Option<KeywordId> {
    match &game.pending_cast {
        Some(pending) => pending.keyword_cast.as_ref().map(|cast| cast.keyword),
        None => game
            .stack
            .iter_top_to_bottom()
            .find_map(|spell| spell.state.cast_for),
    }
}

fn optional_cost_times(options: &[OptionalCost], mode: Option<&CastMode>) -> Vec<u32> {
    if let Some(CastMode::Paying(times)) = mode {
        return times.clone();
    }
    let paid = options.iter().position(|option| match mode {
        Some(CastMode::Kicked) => option.keyword != KeywordId::Buyback,
        Some(CastMode::Buyback) => option.keyword == KeywordId::Buyback,
        Some(CastMode::Entwined) => option.keyword == KeywordId::Entwine,
        Some(CastMode::Offering) => option.keyword == KeywordId::Offering,
        _ => false,
    });
    (0..options.len())
        .map(|index| u32::from(paid == Some(index)))
        .collect()
}

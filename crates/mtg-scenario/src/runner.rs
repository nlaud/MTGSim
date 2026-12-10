use crate::parser::{ScenarioCmd, TargetArg};
use crate::setup::{Script, check_effects};
use anyhow::{Result, anyhow};
use mtg_core::DecisionError;
use mtg_core::combat::{BlockerDamage, CopyDamage, DamageAssignment};
use mtg_core::decision::BlockAssignment;
use mtg_core::{
    CardDef, Decision, DecisionRequest, Game, GameStage, GroupId, ObjectKind, ObjectState, Phase,
    PlayerId, PriorityAction, Qty, Step, TargetChoice,
};
use mtg_ir::mana::ManaColor;
use mtg_ir::obj_ref::CounterKind;

thread_local! {
    /// The group id noted by `remember seat N library top`.
    static REMEMBERED_TOP: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

pub fn run_scenario_commands(cmds: Vec<ScenarioCmd>) -> Result<()> {
    run_scenario_commands_with_cards(cmds, Vec::new())
}

/// Runs a scenario with extra card definitions built elsewhere, each under its name, besides
/// the cards the scenario defines itself. A local tool uses this to run a scenario with real
/// cards from the card database, which never goes into a committed scenario.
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
            // Who holds priority is only known once the game has moved on from the last action.
            if matches!(*cmd, ScenarioCmd::Pass) && game.pending_request.is_none() {
                let _ = game.advance();
            }
            // Declarations and damage divisions come after priority passes, so a request for
            // priority says nothing about who declares.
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
        }
        ScenarioCmd::ZoneSetup { seat, zone, items } if zone == "stickers" => {
            // The stickers the player has access to, numbered from 1 (rule 123.2c).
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
                if item.face_down {
                    state.face_down = true;
                    state.face_down_viewer = Some(PlayerId(s));
                }
                if let Some(owner) = item.owner {
                    state.owner = PlayerId(owner - 1);
                    state.controller = PlayerId(s);
                }

                for (kind_str, count) in &item.counters {
                    let kind = counter_kind(kind_str)?;
                    state.counters.insert(kind, Qty::from(*count));
                }

                let gid = game.gen_group_id();
                match zone.as_str() {
                    "battlefield" => {
                        // A commander named in the setup comes out of the command zone.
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
                        if let Some(def) = game.catalog.get(&card_id) {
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
                            // Rule 310.9a: a battle has a protector, by default the next seat.
                            if def
                                .face
                                .card_types
                                .contains(&mtg_ir::card_type::CardType::Battle)
                            {
                                state.protector = Some((s + 1) % game.players.len());
                            }
                            // An Aura placed here attaches as one that entered (rule 303.4f).
                            state.awaiting_attachment = def.face.enchant_filter.is_some();
                        }
                        game.battlefield
                            .insert(state, Qty::from(item.qty), false, gid);
                    }
                    "hand" => {
                        game.players[s]
                            .hand
                            .insert(state, Qty::from(item.qty), false, gid);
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
                        game.exile.insert(state, Qty::from(item.qty), false, gid);
                    }
                    // Dungeon cards the seat owns outside the game (rule 309.2a).
                    "dungeons" => game.players[s].dungeons_outside.push(card_id.clone()),
                    "attractions" => {
                        // The Attraction deck waits in the command zone (rule 718.2).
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
                    // "circledwb" records white and blue as the colors circled for the card
                    // while the deck was built (rule 207.5).
                    z if z.starts_with("circled") => {
                        let colors = mtg_core::circled::parse_circled(&z["circled".len()..]);
                        game.players[s].circled.push((card_id.clone(), colors));
                    }
                    _ => return Err(anyhow!("Unknown zone for setup: '{zone}'")),
                }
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
            // Moving to another step of the same turn does not end what lasts for the turn.
            if !same_turn {
                game.delayed_triggers.retain(|dt| !dt.until_end_of_turn);
                game.granted_triggers.retain(|gt| !gt.until_end_of_turn);
                // Effects that last until end of turn, such as a prevention shield (rule 615.3).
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
                .or_else(|| find_card_in_graveyard(game, seat, &name))
                .ok_or_else(|| anyhow!("Land '{name}' not found in seat {} hand", seat + 1))?;
            game.submit(Decision::PlayLand { group_id: gid })
                .map_err(|e| {
                    anyhow::Error::new(e).context(format!("Failed to play land '{name}'"))
                })?;
        }
        ScenarioCmd::Cast {
            name,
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
            // A fused or prototyped cast names the choice, such as "Left // Right (Fuse)".
            let lookup = name
                .trim_end_matches(" (Fuse)")
                .trim_end_matches(" (Prototype)")
                .trim_end_matches(" (Kicked)")
                .trim_end_matches(" (Alternative)")
                .trim_end_matches(" (Face down)")
                .trim_end_matches(" (Mutate)")
                .to_string();
            let gid = find_card_in_hand(game, seat, &lookup)
                .or_else(|| find_card_in_exile(game, seat, &lookup))
                .or_else(|| find_card_in_graveyard(game, seat, &lookup))
                .or_else(|| find_card_on_library_top(game, seat, &lookup))
                .or_else(|| find_card_in_command_zone(game, seat, &lookup))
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

            let mut req = game.advance();
            let cast_res: Result<()> = (|| {
                loop {
                    match req {
                        DecisionRequest::ChooseFace { ref options, .. } => {
                            let chosen_idx = options
                                .iter()
                                .position(|opt| opt.name.eq_ignore_ascii_case(&name))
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
                        // A test that names no X answers the question itself.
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
                            let mut chosen = Vec::new();
                            for t in &targets {
                                chosen.push(resolve_target_arg(game, t)?);
                            }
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
            let gid = find_card_on_battlefield(game, s, &name)
                .or_else(|| find_card_in_graveyard(game, s, &name))
                .ok_or_else(|| {
                    anyhow!("Permanent '{name}' not found on seat {seat} battlefield")
                })?;

            let def = game
                .battlefield
                .find(gid)
                .or_else(|| game.players[s].graveyard.find(gid))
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
                0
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

            if let Some(DecisionRequest::ChooseCrew { power, options, .. }) =
                game.pending_request.clone()
            {
                // Tap the first creatures with enough power between them.
                let mut needed = i64::from(power);
                let mut choices = Vec::new();
                for (gid, qty, each) in options {
                    if needed <= 0 {
                        break;
                    }
                    let each = i64::from(each);
                    let take = qty
                        .to_i64()
                        .unwrap_or(i64::MAX)
                        .min((needed + each - 1) / each);
                    choices.push((gid, Qty::from(take)));
                    needed -= take * each;
                }
                game.submit(Decision::ChooseCrew { choices }).map_err(|e| {
                    anyhow::Error::new(e).context(format!("Failed to choose a crew for '{name}'"))
                })?;
            }

            if let Some(DecisionRequest::ChooseSacrifice { count, .. }) =
                game.pending_request.clone()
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

            // With no targets given, the question waits for a later command, as for a cast.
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
                game.submit(Decision::ChooseTargets {
                    targets: chosen_targets,
                })
                .map_err(|e| {
                    anyhow::Error::new(e)
                        .context(format!("Failed to choose targets for ability on '{name}'"))
                })?;
            }

            // A cost that auto pay cannot pay waits for "pays by hand".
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
            match (refused, game.submit(Decision::DeclareAttackers { attacks })) {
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
            match (refused, game.submit(Decision::DeclareAttackers { attacks })) {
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
            attacks: wanted,
            refused,
        } => {
            if game.pending_request.is_none() {
                let _ = game.advance();
            }
            let seat = game.active_player;
            let mut attacks = Vec::with_capacity(wanted.len());
            for (name, qty, defender_seat, defender_object) in &wanted {
                let gid = find_card_on_battlefield(game, seat, name).ok_or_else(|| {
                    anyhow!(
                        "Attacker '{name}' not found on seat {} battlefield",
                        seat + 1
                    )
                })?;
                let target = match defender_object {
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
            match (refused, game.submit(Decision::DeclareAttackers { attacks })) {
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
                // An attacker of that name attacking the deciding player, or else any.
                let named = |att: &&mtg_core::AttackDeclaration| {
                    game.battlefield
                        .find(att.attacker_group)
                        .is_some_and(|g| match &g.state.kind {
                            ObjectKind::Card(cid) => {
                                game.catalog
                                    .get(cid)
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
                    // A joining block blocks the attackers of the block it joins.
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
            // Play goes on to the damage step, where the attacking player divides.
            let mut choices = None;
            for _ in 0..100 {
                match game.advance() {
                    DecisionRequest::AssignCombatDamage { choices: c, .. } => {
                        choices = Some(c);
                        break;
                    }
                    DecisionRequest::Priority { .. } => game.submit(Decision::PassPriority)?,
                    other => return Err(anyhow!("Expected a damage division, got {other:?}")),
                }
            }
            let choices = choices.ok_or_else(|| anyhow!("No attacker has damage to divide"))?;
            let mut assignments: Vec<DamageAssignment> =
                choices.iter().map(|c| c.suggested.clone()).collect();
            for division in &divisions {
                // The attacker of that name whose blockers carry the names given.
                let found = choices.iter().position(|c| {
                    group_name(game, c.attacker)
                        .is_some_and(|n| n.eq_ignore_ascii_case(&division.attacker))
                        && division.blockers.iter().all(|(name, _)| {
                            c.blockers.iter().any(|b| {
                                group_name(game, b.blocker)
                                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
                            })
                        })
                });
                let i = found.ok_or_else(|| {
                    anyhow!("No attacker '{}' with those blockers", division.attacker)
                })?;
                let choice = &choices[i];
                let blockers = choice
                    .blockers
                    .iter()
                    .map(|share| {
                        let named = division.blockers.iter().find(|(name, _)| {
                            group_name(game, share.blocker)
                                .is_some_and(|n| n.eq_ignore_ascii_case(name))
                        });
                        let split = match named {
                            Some((_, split)) => split
                                .iter()
                                .map(|&(copies, each)| CopyDamage {
                                    copies: Qty::from(copies),
                                    each,
                                })
                                .collect(),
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
                                if game.catalog.get(cid).is_some_and(|d| def_has_name(&d, name)))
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
            let id = game.players[seat - 1].library.runs.first().map(|g| g.id.0);
            REMEMBERED_TOP.with(|c| c.set(id));
        }
        ScenarioCmd::ExpectLibraryTopObject { seat, same } => {
            let id = game.players[seat - 1].library.runs.first().map(|g| g.id.0);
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
                            game.catalog.get(cid).map(|d| d.face.name.clone())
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
                .runs
                .iter()
                .take(names.len())
                .filter_map(|g| match &g.state.kind {
                    ObjectKind::Card(cid) => game.catalog.get(cid).map(|d| d.face.name.clone()),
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
                // Only a refusal by the engine counts, not a typo or a step for the wrong seat.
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
                        action: mtg_core::decision::SpecialActionKind::TurnFaceUp,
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
        ScenarioCmd::KeepLegend(index) => {
            let Some(DecisionRequest::ChooseLegend { options, .. }) = game.pending_request.clone()
            else {
                return Err(anyhow!("No legend rule question is pending"));
            };
            let keep = *options
                .get(index.saturating_sub(1))
                .ok_or_else(|| anyhow!("The legend rule question has no pile {index}"))?;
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
                Some((def.name.clone(), def.face.rooms.get(room)?.name.clone()))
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
                    game.stack.runs.iter().find_map(|g| match &g.state.kind {
                        ObjectKind::Card(cid)
                            if g.state.controller.0 == seat - 1
                                && game.catalog.get(cid).is_some_and(|def| {
                                    def.active_name(&g.state).eq_ignore_ascii_case(&name)
                                }) =>
                        {
                            Some(g.id)
                        }
                        _ => None,
                    })
                })
                // An object that left is named through its ability on the stack (rule 120.7).
                .or_else(|| {
                    game.stack.runs.iter().find_map(|g| match &g.state.kind {
                        ObjectKind::Ability(ability)
                            if g.state.controller.0 == seat - 1
                                && ability.source_card_id.as_ref().is_some_and(|cid| {
                                    game.catalog
                                        .get(cid)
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
                            if game.catalog.get(cid).is_some_and(|def| {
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
            // An amount, as in "pay any amount of life" as a permanent enters (rule 607.2g).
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
            let Some(DecisionRequest::ChooseNamed { options, words, .. }) = &game.pending_request
            else {
                return Err(anyhow!("No choice of a value is pending"));
            };
            let label = |value: &mtg_ir::ChosenValue| match value {
                mtg_ir::ChosenValue::Word { index } => words
                    .get(*index)
                    .cloned()
                    .unwrap_or_default()
                    .to_lowercase(),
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
        ScenarioCmd::PassAll => {
            let had_stack = !game.stack.runs.is_empty();
            let had_combat = (!game.attacks.is_empty() || game.step.phase() == Phase::Combat)
                && game.step != Step::EndOfCombat;
            let mut passes = 0;
            while passes < 100 {
                if had_stack
                    && game.stack.runs.is_empty()
                    && game.pending_triggers.is_empty()
                    && game.game_events.is_empty()
                    && !had_combat
                {
                    break;
                }
                if had_combat
                    && (passes > 0 || game.stack.runs.is_empty())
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
                // Nobody passes in the end of combat step yet: the next step of the test does.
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
            // Let the game run its state-based actions, as it does before any real decision.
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
            let Some(DecisionRequest::DiscardToHandSize { seat, .. }) =
                game.pending_request.clone()
            else {
                return Err(anyhow!("No discard is waiting for a choice"));
            };
            let mut card_ids = Vec::new();
            for name in &names {
                card_ids.push(
                    find_card_in_hand(game, seat, name).ok_or_else(|| {
                        anyhow!("Card '{name}' not found in seat {} hand", seat + 1)
                    })?,
                );
            }
            game.submit(Decision::Discard { card_ids })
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
                let picks: Vec<u8> = (0..n).map(|_| rest.next().unwrap_or(0)).collect();
                answer.push((gid, picks));
            }
            game.submit(Decision::ChooseSector { sectors: answer })
                .map_err(|e| anyhow::Error::new(e).context("Failed to choose sectors"))?;
            let _ = game.advance();
        }
        ScenarioCmd::ExpectSector { name, sector } => {
            let want = match sector.as_str() {
                "alpha" => Some(0u8),
                "beta" => Some(1),
                "gamma" => Some(2),
                _ => None,
            };
            let found = game.battlefield.groups.iter().any(|g| {
                game.object_name(&g.state).eq_ignore_ascii_case(&name) && g.state.sector == want
            });
            if !found {
                return Err(anyhow!("No '{name}' is in the {sector} sector"));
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
                            && game.object_name(&g.state).eq_ignore_ascii_case(name)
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
        ScenarioCmd::SpecialStep { name, door } => {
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
                None => mtg_core::decision::SpecialActionKind::TurnFaceUp,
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
            let is_unlocked = group.state.unlocked & (1 << door) != 0;
            if is_unlocked != unlocked {
                return Err(anyhow!(
                    "The {} door of '{name}' is {}, expected {}",
                    if door == 0 { "left" } else { "right" },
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
            let found = game
                .battlefield
                .groups
                .iter()
                .find(|g| game.object_name(&g.state).eq_ignore_ascii_case(&name));
            let actual = found.map_or(0, |g| g.state.stored_die_rolls.len());
            if actual != count {
                return Err(anyhow!(
                    "Expected '{name}' to have {count} stored die rolls, found {actual}"
                ));
            }
        }
        ScenarioCmd::ChoosePay(pay) => {
            game.submit(Decision::PayUnless { pay })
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
                if game.stack.runs.is_empty() {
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
                if game.stack.runs.is_empty() {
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
            // What an untap step does to the seat's permanents: they have been under its
            // control since the turn began (rule 302.6).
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
            // A card in exile that nobody may cast is still a card that cannot be cast.
            let gid = find_card_in_hand(game, s, &name)
                .or_else(|| {
                    (0..game.players.len()).find_map(|o| find_card_in_exile(game, o, &name))
                })
                .or_else(|| find_card_in_graveyard(game, s, &name))
                .or_else(|| find_card_on_library_top(game, s, &name))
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
                // On the battlefield, 'tapped' and 'untapped' count only objects in that
                // state.
                let tapped = match (item.tapped, item.untapped) {
                    (true, _) => Some(true),
                    (_, true) => Some(false),
                    _ => None,
                };
                let actual_qty = match (zone.as_str(), tapped) {
                    ("battlefield", Some(tapped)) => game
                        .battlefield
                        .groups
                        .iter()
                        .filter(|g| {
                            game.effective_controller(g) == s
                                && g.state.tapped == tapped
                                && group_has_name(game, g, &item.name)
                        })
                        .fold(Qty::ZERO, |sum, g| &sum + &g.qty),
                    _ => count_in_zone(game, s, &zone, &item.name),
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
        ScenarioCmd::ExpectCardColor { seat, name, color } => {
            let s_opt = seat.map(|s| s - 1);
            let matching_group = game
                .battlefield
                .groups
                .iter()
                .chain(game.command.groups.iter())
                .chain(game.exile.groups.iter())
                .chain(game.stack.runs.iter())
                .chain(
                    game.players
                        .iter()
                        .flat_map(|p| p.hand.groups.iter().chain(p.graveyard.runs.iter())),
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
            let group = game
                .battlefield
                .groups
                .iter()
                .find(|g| {
                    s_opt.is_none_or(|s| game.effective_controller(g) == s)
                        && group_has_name(game, g, &name)
                })
                .ok_or_else(|| anyhow!("Permanent '{name}' not found on battlefield"))?;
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
            let group = game
                .battlefield
                .groups
                .iter()
                .find(|g| {
                    s_opt.is_none_or(|s| game.effective_controller(g) == s)
                        && group_has_name(game, g, &name)
                })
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
                "graveyard" => game.players[s].graveyard.runs.first(),
                _ => game.players[s].library.runs.first(),
            };
            let matches = top.is_some_and(|g| group_has_name(game, g, &name));
            if !matches {
                return Err(anyhow!("Seat {seat} {zone} top card is not '{name}'"));
            }
        }
        ScenarioCmd::ExpectStackHas { name } => {
            let found = game.stack.runs.iter().any(|r| match &r.state.kind {
                ObjectKind::Card(cid) => game.catalog.get(cid).is_some_and(|def| {
                    def_has_name(&def, &name) || cid.eq_ignore_ascii_case(&name)
                }),
                ObjectKind::Token(t) => t.name.eq_ignore_ascii_case(&name),
                ObjectKind::Ability(ab) => ab.source_card_id.as_deref().is_some_and(|cid| {
                    game.catalog.get(cid).is_some_and(|def| {
                        def_has_name(&def, &name) || cid.eq_ignore_ascii_case(&name)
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
                .ok_or_else(|| anyhow!("Spell '{name}' not found in seat {seat} hand or exile"))?;
            if !game
                .legal_priority_actions(s)
                .contains(&PriorityAction::CastSpell { group_id: gid })
            {
                return Err(anyhow!("Seat {seat} cannot cast '{name}', expected it can"));
            }
        }
        ScenarioCmd::ExpectActivation {
            seat,
            name,
            ability_index,
            can,
        } => {
            let s = seat - 1;
            // A permanent, or else a card in the graveyard with an ability that works there.
            let gid = find_card_on_battlefield(game, s, &name)
                .or_else(|| {
                    game.players[s]
                        .graveyard
                        .runs
                        .iter()
                        .find(|g| group_has_name(game, g, &name))
                        .map(|g| g.id)
                })
                .ok_or_else(|| {
                    anyhow!("'{name}' is not on seat {seat} battlefield or in its graveyard")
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
            if let Some(DecisionRequest::DeclareBlockers { legal_blockers, .. }) =
                &game.pending_request
                && legal_blockers.contains(&group.id)
            {
                return Err(anyhow!(
                    "Seat {seat} can block with '{name}', expected it cannot"
                ));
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
            let group = game
                .battlefield
                .groups
                .iter()
                .find(|g| group_has_name(game, g, &name))
                .ok_or_else(|| anyhow!("No permanent '{name}' on the battlefield"))?;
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

/// The target a scenario line names: a player, or an object of a seat on the battlefield, the
/// stack or in a graveyard.
fn resolve_target_arg(game: &Game, target: &TargetArg) -> Result<TargetChoice> {
    match target {
        TargetArg::Player(seat) => Ok(TargetChoice::Player(PlayerId(seat - 1))),
        TargetArg::Object { seat, name } if name.to_lowercase().starts_with("ability of ") => {
            // "Ability of Test Rod" names the ability on the stack, not its source permanent.
            let source = &name["ability of ".len()..];
            game.stack
                .runs
                .iter()
                .find(|r| {
                    r.state.controller.0 == seat - 1
                        && matches!(&r.state.kind, ObjectKind::Ability(ab)
                        if ab.source_card_id.as_ref().is_some_and(|cid| {
                            game.catalog.get(cid).is_some_and(|def| def_has_name(&def, source))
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

/// The counter kind a test names; an unknown name is a mistake in the test.
fn counter_kind(name: &str) -> Result<CounterKind> {
    CounterKind::from_name(name).ok_or_else(|| anyhow!("Unknown counter kind '{name}'"))
}

fn parse_mana_color(s: &str) -> Result<ManaColor> {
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

pub fn find_card_in_hand(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    for g in &game.players[seat].hand.groups {
        if let ObjectKind::Card(ref cid) = g.state.kind
            && let Some(def) = game.catalog.get(cid)
            && (def_has_name(&def, name)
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
            && let Some(def) = game.catalog.get(cid)
            && (def_has_name(&def, name)
                || cid.eq_ignore_ascii_case(name)
                || def.faces.iter().any(|f| f.name.eq_ignore_ascii_case(name)))
        {
            return Some(g.id);
        }
    }
    None
}

/// The top card of a library, when it has this name.
pub fn find_card_on_library_top(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    let g = game.players[seat].library.runs.first()?;
    if let ObjectKind::Card(ref cid) = g.state.kind
        && let Some(def) = game.catalog.get(cid)
        && def_has_name(&def, name)
    {
        return Some(g.id);
    }
    None
}
pub fn find_card_in_command_zone(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    game.command.groups.iter().find_map(|g| {
        if g.state.owner.0 == seat
            && let ObjectKind::Card(ref cid) = g.state.kind
            && let Some(def) = game.catalog.get(cid)
            && (def_has_name(&def, name) || cid.eq_ignore_ascii_case(name))
        {
            Some(g.id)
        } else {
            None
        }
    })
}

pub fn find_card_in_graveyard(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    for r in &game.players[seat].graveyard.runs {
        if let ObjectKind::Card(ref cid) = r.state.kind
            && let Some(def) = game.catalog.get(cid)
            && (def_has_name(&def, name)
                || cid.eq_ignore_ascii_case(name)
                || def.faces.iter().any(|f| f.name.eq_ignore_ascii_case(name)))
        {
            return Some(r.id);
        }
    }
    None
}

/// The name of a battlefield group's card or token.
pub fn group_name(game: &Game, id: GroupId) -> Option<String> {
    let g = game.battlefield.find(id)?;
    match &g.state.kind {
        ObjectKind::Card(cid) => game
            .catalog
            .get(cid)
            .map(|def| def.active_name(&g.state).to_string()),
        ObjectKind::Token(t) => Some(token_face(t, g.state.current_face).name.clone()),
        ObjectKind::Ability(ab) => ab
            .source_card_id
            .as_ref()
            .and_then(|cid| game.catalog.get(cid))
            .map(|def| def.face.name.clone()),
    }
}

pub fn find_card_on_battlefield(game: &Game, seat: usize, name: &str) -> Option<GroupId> {
    for g in &game.battlefield.groups {
        if game.effective_controller(g) == seat {
            match &g.state.kind {
                ObjectKind::Card(_) if g.state.melded.is_some() => {
                    if group_has_name(game, g, name) {
                        return Some(g.id);
                    }
                }
                ObjectKind::Card(cid) => {
                    if let Some(def) = game.catalog.get(cid)
                        && (def.active_name(&g.state).eq_ignore_ascii_case(name)
                            || (def.layout == mtg_ir::CardLayout::Split
                                && def.name.eq_ignore_ascii_case(name))
                            || cid.eq_ignore_ascii_case(name))
                    {
                        return Some(g.id);
                    }
                }
                ObjectKind::Token(_) => {
                    if group_has_name(game, g, name) {
                        return Some(g.id);
                    }
                }
                ObjectKind::Ability(ab) => {
                    if let Some(ref cid) = ab.source_card_id
                        && let Some(def) = game.catalog.get(cid)
                        && (def.active_name(&g.state).eq_ignore_ascii_case(name)
                            || cid.eq_ignore_ascii_case(name))
                    {
                        return Some(g.id);
                    }
                }
            }
        }
    }
    None
}

/// Finds the object a test names as a target. A name can fit several objects, such as a
/// permanent and a triggered ability it put on the stack: the one that is a legal target of the
/// pending choice wins, else the battlefield, the stack and the graveyard in that order.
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
    for r in &game.stack.runs {
        if r.state.controller.0 == seat {
            match &r.state.kind {
                ObjectKind::Card(cid) => {
                    if let Some(def) = game.catalog.get(cid)
                        && (def_has_name(&def, name) || cid.eq_ignore_ascii_case(name))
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
                        && let Some(def) = game.catalog.get(cid)
                        && (def_has_name(&def, name) || cid.eq_ignore_ascii_case(name))
                    {
                        return Some(r.id);
                    }
                }
            }
        }
    }
    None
}

pub fn group_has_name(game: &Game, group: &mtg_core::Group, name: &str) -> bool {
    // A name that an effect gave the permanent counts, and so does every nonlegendary creature
    // card name for an object that has all of them (rules 612.7 and 612.8).
    if game.battlefield.find(group.id).is_some() {
        let chars = game.compute_characteristics(group);
        if chars.name.eq_ignore_ascii_case(name) {
            return true;
        }
        if chars.all_creature_names
            && let Some(def) = game.catalog.get(&name.to_lowercase().replace(' ', "-"))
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
            .and_then(|m| game.catalog.get(&m.result))
            .is_some_and(|def| def.name.eq_ignore_ascii_case(name)),
        ObjectKind::Card(cid) => game.catalog.get(cid).is_some_and(|def| {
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
                    .and_then(|id| game.catalog.get(id))
                    .is_some_and(|def| def.name.eq_ignore_ascii_case(name))
        }
        ObjectKind::Ability(ab) => ab.source_card_id.as_deref().is_some_and(|cid| {
            game.catalog
                .get(cid)
                .is_some_and(|def| def_has_name(&def, name) || cid.eq_ignore_ascii_case(name))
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
                            if let Some(def) = game.catalog.get(cid)
                                && (def.active_name(&g.state).eq_ignore_ascii_case(name)
                                    || cid.eq_ignore_ascii_case(name))
                            {
                                count += &g.qty;
                            }
                        }
                        // A double-faced token goes by the face that is up (rule 707.10g).
                        ObjectKind::Token(_) => {
                            if group_has_name(game, g, name) {
                                count += &g.qty;
                            }
                        }
                        ObjectKind::Ability(ab) => {
                            if let Some(ref cid) = ab.source_card_id
                                && let Some(def) = game.catalog.get(cid)
                                && (def_has_name(&def, name) || cid.eq_ignore_ascii_case(name))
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
                    && let Some(def) = game.catalog.get(cid)
                    && (def_has_name(&def, name) || cid.eq_ignore_ascii_case(name))
                {
                    count += &g.qty;
                }
            }
        }
        "graveyard" => {
            for g in &game.players[seat].graveyard.runs {
                if let ObjectKind::Card(ref cid) = g.state.kind
                    && let Some(def) = game.catalog.get(cid)
                    && (public_card_has_name(&def, &g.state, name)
                        || cid.eq_ignore_ascii_case(name))
                {
                    count += &g.qty;
                }
            }
        }
        "library" => {
            for g in &game.players[seat].library.runs {
                if let ObjectKind::Card(ref cid) = g.state.kind
                    && let Some(def) = game.catalog.get(cid)
                    && (def_has_name(&def, name) || cid.eq_ignore_ascii_case(name))
                {
                    count += &g.qty;
                }
            }
        }
        "stack" => {
            for g in &game.stack.runs {
                if g.state.controller.0 == seat
                    && let ObjectKind::Card(ref cid) = g.state.kind
                    && let Some(def) = game.catalog.get(cid)
                    && (def_has_name(&def, name) || cid.eq_ignore_ascii_case(name))
                {
                    count += &g.qty;
                }
            }
        }
        "attractions" => {
            for st in &game.attraction_decks[seat] {
                if let ObjectKind::Card(ref cid) = st.kind
                    && let Some(def) = game.catalog.get(cid)
                    && (def_has_name(&def, name) || cid.eq_ignore_ascii_case(name))
                {
                    count += &Qty::ONE;
                }
            }
        }
        "command" => {
            for g in &game.command.groups {
                if g.state.owner.0 == seat
                    && let ObjectKind::Card(ref cid) = g.state.kind
                    && let Some(def) = game.catalog.get(cid)
                    && (def_has_name(&def, name) || cid.eq_ignore_ascii_case(name))
                {
                    count += &g.qty;
                }
            }
        }
        "exile" => {
            for g in &game.exile.groups {
                if g.state.owner.0 == seat
                    && let ObjectKind::Card(ref cid) = g.state.kind
                    && let Some(def) = game.catalog.get(cid)
                    && (public_card_has_name(&def, &g.state, name)
                        || cid.eq_ignore_ascii_case(name))
                {
                    count += &g.qty;
                }
            }
        }
        _ => {}
    }
    count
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
        "stack" => game
            .stack
            .runs
            .iter()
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

/// Whether a card in a graveyard or in exile is called `name`. A double-faced card there has only
/// the characteristics of the face that is up, its front face (rule 712.8a), so the name of its
/// other face does not match. Other cards match as `def_has_name` does.
fn public_card_has_name(def: &CardDef, state: &mtg_core::ObjectState, name: &str) -> bool {
    use mtg_ir::layout::CardLayout;
    match def.layout {
        CardLayout::Transform | CardLayout::ModalDfc | CardLayout::Reversible => {
            def.name.eq_ignore_ascii_case(name) || def.active_name(state).eq_ignore_ascii_case(name)
        }
        _ => def_has_name(def, name),
    }
}

/// Whether a card definition is called `name`, as a whole card or by any of its faces.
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
                            .get(cid)
                            .map(|d| d.face.name.clone())
                            .unwrap_or_else(|| cid.clone()),
                        _ => "Object".to_string(),
                    };
                    format!("{} x{}", name, g.qty)
                })
                .collect();
            out.push_str(&format!("  Hand: {}\n", names.join(", ")));
        }

        if p.graveyard.runs.is_empty() {
            out.push_str("  Graveyard: (empty)\n");
        } else {
            let names: Vec<_> = p
                .graveyard
                .runs
                .iter()
                .map(|r| {
                    let name = match &r.state.kind {
                        ObjectKind::Card(cid) => game
                            .catalog
                            .get(cid)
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
                            .get(cid)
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

    if game.stack.runs.is_empty() {
        out.push_str("Stack: (empty)\n");
    } else {
        out.push_str("Stack:\n");
        for r in &game.stack.runs {
            let name = match &r.state.kind {
                ObjectKind::Card(cid) => game
                    .catalog
                    .get(cid)
                    .map(|d| d.face.name.clone())
                    .unwrap_or_else(|| cid.clone()),
                ObjectKind::Token(t) => t.name.clone(),
                ObjectKind::Ability(_) => format!("Ability of {}", game.object_name(&r.state)),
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

/// The face of a token that is up: a double-faced token turns to its back face.
fn token_face(token: &mtg_core::TokenDef, current_face: usize) -> &mtg_core::TokenDef {
    match (&token.back, current_face) {
        (Some(back), 1) => back,
        _ => token,
    }
}

use super::{EffectCheck, PermanentEffectState, check_player_ref_resolved};
use crate::day_night::DayNight;
use crate::events::GameEventKind;
use crate::game::{Game, LogEvent};
use crate::object::{Group, GroupId, ObjectKind, TargetChoice};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::turn::{Phase, Step};
use mtg_ir::ManaProduction;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, Effect, TurnChange};
use mtg_ir::obj_ref::PlayerRef;
use mtg_ir::replacement::{DamageModification, ReplacementEffect, ReplacementKind};
use mtg_ir::trigger::DamageTargetFilter;

#[derive(Clone, Debug)]
pub struct StateSnapshot {
    pub monarch: Option<usize>,
    pub initiative: Option<usize>,
    pub day_night: Option<DayNight>,
    pub speed: Vec<Option<u32>>,
    pub mana_total: Vec<Qty>,
    pub dungeon: Vec<Option<(GroupId, usize)>>,
    pub delayed_triggers: usize,
    pub granted_triggers: usize,
    pub pending_triggers: usize,
    pub next_spell_effects: usize,
    pub extra_turns: usize,
    pub skips: usize,
    pub added_parts: usize,
    pub pending_player_control: Vec<Option<usize>>,
    pub phase: Phase,
    pub step: Step,
    pub affected: Vec<(GroupId, Qty)>,
    pub attach: Option<(GroupId, GroupId)>,
    pub doors: Option<(usize, usize)>,
    pub note_card: bool,
    pub stored_dice: usize,
}

impl StateSnapshot {
    pub fn take(game: &Game, eff: &Effect, controller: usize, context: &ResolutionContext) -> Self {
        let affected_of = |target: &Affected| -> Vec<(GroupId, Qty)> {
            game.get_affected_groups(target, controller, context)
                .into_iter()
                .map(|(gid, qty, _)| (gid, qty))
                .collect()
        };
        let affected = match eff {
            Effect::Transform { target }
            | Effect::Flip { target }
            | Effect::TurnFaceDown { target }
            | Effect::TurnFaceUp { target }
            | Effect::SetPrepared { target, .. }
            | Effect::GrantTrigger { target, .. }
            | Effect::ChangeText { target, .. }
            | Effect::ExchangeText { target }
            | Effect::RevealFaceDown { target, .. }
            | Effect::UnlockDoor { target }
            | Effect::LockDoor { target } => affected_of(target),
            _ => Vec::new(),
        };
        let first_target = || match context.current_targets.first() {
            Some(TargetChoice::Object(gid)) => Some(*gid),
            _ => None,
        };
        let attach = match eff {
            Effect::Attach { .. } => {
                let source = context
                    .source_snapshot
                    .as_ref()
                    .map(|s| s.old_group_id)
                    .unwrap_or(context.source);
                first_target().and_then(|target| {
                    let target_group = game.battlefield.find(target)?;
                    let source_chars = game
                        .compute_characteristics(game.battlefield.find(source)?)
                        .subtypes
                        .clone();
                    let fortification = source_chars
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case("Fortification"));
                    let source_is_creature = game
                        .compute_characteristics(game.battlefield.find(source)?)
                        .card_types
                        .contains(&CardType::Creature);
                    if source_is_creature {
                        return None;
                    }
                    let wanted = if fortification {
                        CardType::Land
                    } else {
                        CardType::Creature
                    };
                    let chars = game.compute_characteristics(target_group);
                    (chars.card_types.contains(&wanted) && chars.controller == controller)
                        .then_some((source, target))
                })
            }
            Effect::AttachCreatedToken { .. } => game
                .last_created_token
                .filter(|token| game.battlefield.find(*token).is_some())
                .zip(first_target().filter(|t| game.battlefield.find(*t).is_some())),
            _ => None,
        };
        let doors = match (eff, affected.as_slice()) {
            (Effect::UnlockDoor { .. } | Effect::LockDoor { .. }, [(gid, _)]) => Some((
                game.locked_doors(*gid).len(),
                game.unlocked_doors(*gid).len(),
            )),
            _ => None,
        };
        let note_card = matches!(eff, Effect::NoteCardName { .. })
            && game.battlefield.find(context.source_permanent()).is_some()
            && context.current_targets.iter().any(|t| match t {
                TargetChoice::Object(gid) => game
                    .last_known_card_state(*gid)
                    .is_some_and(|state| matches!(state.kind, ObjectKind::Card(_))),
                TargetChoice::Player(_) | TargetChoice::Skipped => false,
            });
        let stored_dice = game
            .battlefield
            .find(context.source_permanent())
            .map_or(0, |g| g.state.stored_die_rolls.len());
        Self {
            monarch: game.monarch,
            initiative: game.initiative,
            day_night: game.day_night,
            speed: game.players.iter().map(|p| p.speed).collect(),
            mana_total: game.players.iter().map(|p| p.mana_pool.total()).collect(),
            dungeon: (0..game.players.len())
                .map(|seat| game.dungeon_of(seat))
                .collect(),
            delayed_triggers: game.delayed_triggers.len(),
            granted_triggers: game.granted_triggers.len(),
            pending_triggers: game.pending_triggers.len(),
            next_spell_effects: game.next_spell_effects.len(),
            extra_turns: game.turn_plan.extra_turns.len(),
            skips: game.turn_plan.skips.len(),
            added_parts: game.turn_plan.added.len(),
            pending_player_control: game.pending_player_control.clone(),
            phase: game.phase,
            step: game.step,
            affected,
            attach,
            doors,
            note_card,
            stored_dice,
        }
    }
}

pub(super) fn verify(check: &EffectCheck, eff: &Effect) -> Result<(), String> {
    match eff {
        Effect::AddMana { player, mana } | Effect::AddRestrictedMana { player, mana, .. } => {
            verify_add_mana(check, player, mana)
        }
        Effect::BecomeMonarch { player } => verify_designation(
            check,
            "BecomeMonarch",
            player,
            check.snap.state.monarch,
            check.game.monarch,
        ),
        Effect::TakeInitiative { player } => verify_designation(
            check,
            "TakeInitiative",
            player,
            check.snap.state.initiative,
            check.game.initiative,
        ),
        Effect::BecomeDayNight { night, from_other } => {
            verify_become_day_night(check, *night, *from_other)
        }
        Effect::IncreaseSpeed { player } => verify_increase_speed(check, player),
        Effect::RadiationCheck { player } => verify_radiation_check(check, player),
        Effect::ControlPlayer { player } => verify_control_player(check, player),
        Effect::EndTurnOrPhase { combat_only } => verify_end_turn_or_phase(check, *combat_only),
        Effect::TurnStructure { change } => verify_turn_structure(check, *change),
        Effect::Venture => verify_venture(check, None),
        Effect::VentureInto { subtype } => verify_venture(check, Some(subtype)),
        Effect::CreateDelayedTrigger { .. } => verify_growth(
            "CreateDelayedTrigger",
            check.snap.state.delayed_triggers + 1,
            check.game.delayed_triggers.len(),
        ),
        Effect::ReflexiveTrigger { .. } => verify_growth(
            "ReflexiveTrigger",
            check.snap.state.pending_triggers + 1,
            check.game.pending_triggers.len(),
        ),
        Effect::NextSpellCostReduction { .. } => verify_growth(
            "NextSpellCostReduction",
            check.snap.state.next_spell_effects + 1,
            check.game.next_spell_effects.len(),
        ),
        Effect::GrantTrigger { .. } => verify_growth(
            "GrantTrigger",
            check.snap.state.granted_triggers + check.snap.state.affected.len(),
            check.game.granted_triggers.len(),
        ),
        Effect::CreateReplacement { replacement, .. } => {
            verify_create_replacement(check, replacement)
        }
        Effect::BecomeAura { .. } => verify_become_aura(check),
        Effect::Attach { .. } | Effect::AttachCreatedToken { .. } => verify_attached(check, eff),
        Effect::Unattach => verify_unattach(check),
        Effect::Transform { .. } => verify_transform(check),
        Effect::Flip { .. } => verify_flip(check),
        Effect::TurnFaceDown { .. } => verify_turn_face_down(check),
        Effect::TurnFaceUp { .. } => verify_turn_face_up(check),
        Effect::SetPrepared { prepared, .. } => verify_set_prepared(check, *prepared),
        Effect::SetClassLevel { level } => verify_set_class_level(check, *level),
        Effect::BecomeSolved => verify_become_solved(check),
        Effect::NoteAmount { .. } => verify_note_amount(check),
        Effect::GameResult { player, result } => verify_game_result(check, player, *result),
        Effect::ChangeText {
            from: Some(_),
            to: Some(_),
            ..
        } => verify_growth(
            "ChangeText",
            check.snap.continuous_effects_len + 1,
            check.game.continuous_effects.len(),
        ),
        Effect::NextSpellGains { gains, .. } => verify_growth(
            "NextSpellGains",
            check.snap.continuous_effects_len + usize::from(!gains.is_empty()),
            check.game.continuous_effects.len(),
        ),
        Effect::ExchangeText { .. } => verify_exchange_text(check),
        Effect::UnlockDoor { .. } => verify_door(check, true),
        Effect::LockDoor { .. } => verify_door(check, false),
        Effect::RevealFaceDown { .. } => verify_reveal_face_down(check),
        Effect::NoteCardName { .. } => verify_note_card_name(check),
        Effect::RestartGame { .. } => {
            if check.game.pending_restart.is_none() {
                return Err("RestartGame: no restart is pending".into());
            }
            Ok(())
        }
        Effect::RerollStoredDice { any_number: false } => verify_reroll_stored_dice(check),
        Effect::FlipCoin { player, .. } => verify_flip_coin(check, player),
        Effect::RollDie { player, dice, .. } => verify_roll_die(check, player, dice),
        _ => Ok(()),
    }
}

fn verify_growth(label: &str, expected: usize, actual: usize) -> Result<(), String> {
    if actual != expected {
        return Err(format!(
            "{label}: expected {expected} records, got {actual}"
        ));
    }
    Ok(())
}

fn alive_recipients(
    check: &EffectCheck,
    player: &PlayerRef,
    label: &str,
) -> Result<Vec<usize>, String> {
    let seats = check
        .game
        .eval_context_player(player, check.controller, check.context);
    check_player_ref_resolved(player, &seats, label)?;
    Ok(seats
        .into_iter()
        .filter(|&s| !check.snap.players[s].lost)
        .collect())
}

fn verify_add_mana(
    check: &EffectCheck,
    player: &PlayerRef,
    mana: &ManaProduction,
) -> Result<(), String> {
    let EffectCheck {
        game,
        context,
        snap,
        modified_by_other_rules,
        ..
    } = *check;
    let recipients = alive_recipients(check, player, "AddMana")?;
    let ManaProduction::Fixed(cost) = mana else {
        for &seat in &recipients {
            if game.players[seat].mana_pool.total() < snap.state.mana_total[seat] {
                return Err(format!("AddMana: seat {seat} lost mana from its pool"));
            }
        }
        return Ok(());
    };
    let symbols =
        cost.white + cost.blue + cost.black + cost.red + cost.green + cost.colorless + cost.generic;
    let expected_gain = &Qty::from(symbols) * &context.batch_qty;
    for seat in 0..game.players.len() {
        let before = &snap.state.mana_total[seat];
        let after = game.players[seat].mana_pool.total();
        let expected = if recipients.contains(&seat) {
            before + &expected_gain
        } else {
            before.clone()
        };
        if after != expected && !modified_by_other_rules {
            return Err(format!(
                "AddMana: seat {seat} pool should hold {expected:?} mana, holds {after:?}"
            ));
        }
    }
    Ok(())
}

fn verify_designation(
    check: &EffectCheck,
    label: &str,
    player: &PlayerRef,
    before: Option<usize>,
    after: Option<usize>,
) -> Result<(), String> {
    let recipients = alive_recipients(check, player, label)?;
    let expected = recipients.last().copied().or(before);
    if after != expected && !check.modified_by_other_rules {
        return Err(format!(
            "{label}: expected holder {expected:?}, got {after:?}"
        ));
    }
    Ok(())
}

fn verify_become_day_night(
    check: &EffectCheck,
    night: bool,
    from_other: bool,
) -> Result<(), String> {
    let wanted = if night {
        DayNight::Night
    } else {
        DayNight::Day
    };
    let before = check.snap.state.day_night;
    let expected = if from_other && (before == Some(wanted) || before.is_none()) {
        before
    } else {
        Some(wanted)
    };
    if check.game.day_night != expected && !check.modified_by_other_rules {
        return Err(format!(
            "BecomeDayNight: expected {expected:?}, got {:?}",
            check.game.day_night
        ));
    }
    Ok(())
}

fn verify_increase_speed(check: &EffectCheck, player: &PlayerRef) -> Result<(), String> {
    let seats = check
        .game
        .eval_context_player(player, check.controller, check.context);
    check_player_ref_resolved(player, &seats, "IncreaseSpeed")?;
    for seat in seats {
        let before = check.snap.state.speed[seat];
        let expected = Some(before.map_or(1, |s| (s + 1).min(mtg_ir::player_stat::MAX_SPEED)));
        let after = check.game.players[seat].speed;
        if after != expected {
            return Err(format!(
                "IncreaseSpeed: seat {seat} speed {before:?} should become {expected:?}, got {after:?}"
            ));
        }
    }
    Ok(())
}

fn verify_radiation_check(check: &EffectCheck, player: &PlayerRef) -> Result<(), String> {
    let EffectCheck {
        game,
        snap,
        modified_by_other_rules,
        ..
    } = *check;
    for seat in alive_recipients(check, player, "RadiationCheck")? {
        let before = &snap.players[seat];
        let rad = before
            .counters
            .get(&mtg_ir::obj_ref::CounterKind::Rad)
            .and_then(Qty::to_usize)
            .unwrap_or(0);
        let milled = rad.min(before.library_count);
        let library = game.players[seat]
            .library
            .total_count()
            .to_usize()
            .unwrap_or(0);
        if library != before.library_count - milled && !modified_by_other_rules {
            return Err(format!(
                "RadiationCheck: seat {seat} with {rad} rad counters should mill {milled} cards, library went {} to {library}",
                before.library_count
            ));
        }
        let rad_after = game.players[seat]
            .counters
            .get(&mtg_ir::obj_ref::CounterKind::Rad)
            .and_then(Qty::to_usize)
            .unwrap_or(0);
        if rad_after > rad {
            return Err(format!(
                "RadiationCheck: seat {seat} rad counters rose from {rad} to {rad_after}"
            ));
        }
    }
    Ok(())
}

fn verify_control_player(check: &EffectCheck, player: &PlayerRef) -> Result<(), String> {
    let seats = check
        .game
        .eval_context_player(player, check.controller, check.context);
    check_player_ref_resolved(player, &seats, "ControlPlayer")?;
    for seat in seats {
        let expected = (seat != check.controller).then_some(check.controller);
        let after = check
            .game
            .pending_player_control
            .get(seat)
            .copied()
            .flatten();
        if after != expected {
            return Err(format!(
                "ControlPlayer: seat {seat} should be controlled by {expected:?} next turn, got {after:?}"
            ));
        }
    }
    Ok(())
}

fn verify_end_turn_or_phase(check: &EffectCheck, combat_only: bool) -> Result<(), String> {
    let EffectCheck { game, snap, .. } = *check;
    if combat_only && snap.state.phase != Phase::Combat {
        if game.phase != snap.state.phase || game.step != snap.state.step {
            return Err(
                "EndTurnOrPhase: a combat-only effect moved the game outside combat".into(),
            );
        }
        return Ok(());
    }
    let expected = if combat_only {
        Step::PostCombatMain
    } else {
        Step::Cleanup
    };
    if game.step != expected {
        return Err(format!(
            "EndTurnOrPhase: expected the game at {expected:?}, it is at {:?}",
            game.step
        ));
    }
    Ok(())
}

fn verify_turn_structure(check: &EffectCheck, change: TurnChange) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        snap,
        ..
    } = *check;
    let state = &snap.state;
    let active = controller == game.active_player;
    let (label, before, after, grows) = match change {
        TurnChange::ExtraTurn => (
            "extra turns",
            state.extra_turns,
            game.turn_plan.extra_turns.len(),
            true,
        ),
        TurnChange::SkipNextTurn | TurnChange::SkipNext(_) => {
            ("skips", state.skips, game.turn_plan.skips.len(), true)
        }
        TurnChange::AdditionalCombat { .. }
        | TurnChange::AdditionalStepAfterPhase(_)
        | TurnChange::AdditionalStep(_) => (
            "added parts",
            state.added_parts,
            game.turn_plan.added.len(),
            active,
        ),
    };
    let expected = before + usize::from(grows);
    if after != expected {
        return Err(format!(
            "TurnStructure: {label} should number {expected}, got {after}"
        ));
    }
    Ok(())
}

fn verify_venture(check: &EffectCheck, subtype: Option<&String>) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        snap,
        ..
    } = *check;
    let before = snap.state.dungeon[controller];
    let after = game.dungeon_of(controller);
    if before.is_none() && after.is_none() {
        let candidates = game.catalog.dungeons(subtype.map(String::as_str));
        let outside = &game.players[controller].dungeons_outside;
        if !candidates.is_empty() || !outside.is_empty() {
            return Err("Venture: no dungeon was entered".into());
        }
        return Ok(());
    }
    if before.is_some() && before == after {
        return Err("Venture: the venture marker did not move".into());
    }
    Ok(())
}

fn verify_create_replacement(
    check: &EffectCheck,
    effect: &ReplacementEffect,
) -> Result<(), String> {
    if let ReplacementKind::Damage {
        target_filter: Some(DamageTargetFilter::Creature(Some(filter))),
        modification: DamageModification::PreventNext(_),
        ..
    } = &effect.kind
    {
        let source = check
            .context
            .source_snapshot
            .as_ref()
            .map_or(check.context.source, |snapshot| snapshot.old_group_id);
        if check
            .game
            .creatures_to_shield(filter, source, check.controller)
            .is_empty()
        {
            return Ok(());
        }
    }
    if check.game.replacement_effects.len() <= check.snap.replacement_effects_len {
        return Err("CreateReplacement: no replacement effect was registered".into());
    }
    Ok(())
}

fn verify_become_aura(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        context,
        snap,
        ..
    } = *check;
    let source = context
        .source_snapshot
        .as_ref()
        .map(|s| s.old_group_id)
        .unwrap_or(context.source);
    let on_battlefield = snap.battlefield.contains_key(&source);
    let added = game.continuous_effects.len()
        - snap
            .continuous_effects_len
            .min(game.continuous_effects.len());
    if on_battlefield && added != 3 {
        return Err(format!(
            "BecomeAura: expected 3 continuous effects (enchantment, Aura, no tap abilities), got {added}"
        ));
    }
    Ok(())
}

fn verify_attached(check: &EffectCheck, eff: &Effect) -> Result<(), String> {
    let EffectCheck { game, snap, .. } = *check;
    let Some((source, target)) = snap.state.attach else {
        return Ok(());
    };
    let already = snap
        .battlefield
        .get(&source)
        .is_some_and(|s| s.attached_to == Some(target));
    let attached = game.game_events[snap.game_event_cursor..].iter().any(|e| {
        matches!(
            e.kind,
            GameEventKind::Attached {
                target: Some(_),
                ..
            }
        )
    });
    if !already && !attached {
        let label = if matches!(eff, Effect::Attach { .. }) {
            "Attach"
        } else {
            "AttachCreatedToken"
        };
        return Err(format!(
            "{label}: {source} did not become attached to {target}"
        ));
    }
    Ok(())
}

fn verify_unattach(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        context,
        snap,
        ..
    } = *check;
    let source = context
        .source_snapshot
        .as_ref()
        .map(|s| s.old_group_id)
        .unwrap_or(context.source);
    let was_attached = snap
        .battlefield
        .get(&source)
        .is_some_and(|s| s.attached_to.is_some());
    if !was_attached {
        return Ok(());
    }
    let detached = game.game_events[snap.game_event_cursor..]
        .iter()
        .any(|e| matches!(e.kind, GameEventKind::Unattached { .. }));
    if !detached {
        return Err(format!("Unattach: {source} stayed attached"));
    }
    Ok(())
}

fn whole_group<'a>(
    check: &'a EffectCheck,
) -> impl Iterator<Item = (GroupId, &'a PermanentEffectState)> + 'a {
    check.snap.state.affected.iter().filter_map(|(gid, qty)| {
        let before = check.snap.battlefield.get(gid)?;
        (*qty == before.qty && check.game.battlefield.find(*gid).is_some())
            .then_some((*gid, before))
    })
}

fn can_turn_over(game: &Game, gid: GroupId, before: &PermanentEffectState) -> bool {
    if before.face_down || before.merged {
        return false;
    }
    if game.battlefield.find(gid).is_some_and(|g| {
        game.with_characteristics(g, |c| {
            c.cant_transform || crate::keywords::daybound::turns_with_the_day(&c.keywords)
        })
    }) {
        return false;
    }
    if crate::multiface::destination_is_instant_or_sorcery(
        game.catalog.as_ref(),
        &before.kind,
        before.current_face,
    ) {
        return false;
    }
    match &before.kind {
        ObjectKind::Card(id) => game.catalog.peek(id).is_some_and(|d| {
            matches!(
                d.layout,
                mtg_ir::CardLayout::Transform | mtg_ir::CardLayout::ModalDfc
            ) && d.faces.len() >= 2
        }),
        ObjectKind::Token(t) => t.back.is_some(),
        ObjectKind::Ability(_) => false,
    }
}

fn verify_transform(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck {
        game,
        context,
        modified_by_other_rules,
        ..
    } = *check;
    for (gid, before) in whole_group(check) {
        if !can_turn_over(game, gid, before) {
            continue;
        }
        let transformed_since_stack = context.source_snapshot.as_ref().is_some_and(|s| {
            s.old_group_id == gid
                && game
                    .battlefield
                    .find(gid)
                    .is_some_and(|g| g.state.transform_count != s.state.transform_count)
        });
        let after = game.battlefield.find(gid).map(|g| g.state.current_face);
        if after == Some(before.current_face)
            && !transformed_since_stack
            && !modified_by_other_rules
        {
            return Err(format!("Transform: permanent {gid} did not transform"));
        }
    }
    Ok(())
}

fn verify_flip(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck { game, .. } = *check;
    for (gid, before) in whole_group(check) {
        let ObjectKind::Card(id) = &before.kind else {
            continue;
        };
        let flippable = before.current_face == 0
            && !before.merged
            && game
                .catalog
                .peek(id)
                .is_some_and(|d| d.layout == mtg_ir::CardLayout::Flip && d.faces.len() >= 2);
        let after = game.battlefield.find(gid).map(|g| g.state.current_face);
        if flippable && after == Some(0) {
            return Err(format!("Flip: permanent {gid} did not flip"));
        }
    }
    Ok(())
}

fn verify_turn_face_down(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck { game, .. } = *check;
    for (gid, before) in whole_group(check) {
        let single_faced = match &before.kind {
            ObjectKind::Token(token) => token.back.is_none(),
            kind => game
                .get_card_def(kind)
                .is_some_and(|d| d.faces.len() <= 1 || d.layout == mtg_ir::CardLayout::Split),
        };
        if before.face_down || before.melded || before.merged || !single_faced {
            continue;
        }
        let still_up = game
            .battlefield
            .find(gid)
            .is_some_and(|g| !g.state.face_down);
        if still_up {
            return Err(format!("TurnFaceDown: permanent {gid} stayed face up"));
        }
    }
    Ok(())
}

fn verify_turn_face_up(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck { game, .. } = *check;
    for (gid, before) in whole_group(check) {
        if !before.face_down {
            continue;
        }
        let Some(group) = game.battlefield.find(gid) else {
            continue;
        };
        let waiting_on_player = !game.turn_up_choices.is_empty();
        if group.state.face_down
            && !game.merged_has_instant_or_sorcery(&group.state)
            && !waiting_on_player
        {
            return Err(format!("TurnFaceUp: permanent {gid} stayed face down"));
        }
    }
    Ok(())
}

fn verify_set_prepared(check: &EffectCheck, prepared: bool) -> Result<(), String> {
    let EffectCheck { game, .. } = *check;
    for (gid, before) in whole_group(check) {
        if before.prepared == prepared || (prepared && !game.has_prepare_spell(&before.kind)) {
            continue;
        }
        let after = game.battlefield.find(gid).map(|g| g.state.prepared);
        if after != Some(prepared) {
            return Err(format!(
                "SetPrepared: permanent {gid} should be prepared={prepared}"
            ));
        }
    }
    Ok(())
}

fn source_permanent(check: &EffectCheck) -> Option<GroupId> {
    let source = check.context.source_permanent();
    check
        .snap
        .battlefield
        .contains_key(&source)
        .then_some(source)
}

fn verify_set_class_level(check: &EffectCheck, level: u32) -> Result<(), String> {
    let Some(source) = source_permanent(check) else {
        return Ok(());
    };
    match check.game.battlefield.find(source) {
        Some(g) if g.state.class_level != level => Err(format!(
            "SetClassLevel: class {source} is level {}, expected {level}",
            g.state.class_level
        )),
        _ => Ok(()),
    }
}

fn another_of_its_pile_is_solved(game: &Game, case: &Group) -> bool {
    game.battlefield
        .groups
        .iter()
        .any(|other| other.state.solved && other.state.kind == case.state.kind)
}

fn verify_become_solved(check: &EffectCheck) -> Result<(), String> {
    let Some(source) = source_permanent(check) else {
        return Ok(());
    };
    match check.game.battlefield.find(source) {
        Some(g) if !g.state.solved && !another_of_its_pile_is_solved(check.game, g) => {
            Err(format!("BecomeSolved: case {source} is not solved"))
        }
        _ => Ok(()),
    }
}

fn verify_note_amount(check: &EffectCheck) -> Result<(), String> {
    let Some(source) = source_permanent(check) else {
        return Ok(());
    };
    match check.game.battlefield.find(source) {
        Some(g) if !matches!(g.state.chosen, Some(mtg_ir::ChosenValue::Amount { .. })) => {
            Err(format!("NoteAmount: {source} noted no amount"))
        }
        _ => Ok(()),
    }
}

fn verify_game_result(
    check: &EffectCheck,
    player: &PlayerRef,
    result: mtg_ir::effect::GameResultKind,
) -> Result<(), String> {
    let EffectCheck { game, .. } = *check;
    let seats = game.eval_context_player(player, check.controller, check.context);
    check_player_ref_resolved(player, &seats, "GameResult")?;
    for seat in seats {
        let p = &game.players[seat];
        let done = match result {
            mtg_ir::effect::GameResultKind::Win => p.won_game || p.lost,
            mtg_ir::effect::GameResultKind::Lose => p.lost || game.is_over(),
            mtg_ir::effect::GameResultKind::Draw => game.is_over(),
        };
        if !done {
            return Err(format!("GameResult: {result:?} did not reach seat {seat}"));
        }
    }
    Ok(())
}

fn verify_exchange_text(check: &EffectCheck) -> Result<(), String> {
    let pair = check.snap.state.affected.len() == 2;
    let expected = check.snap.continuous_effects_len + if pair { 2 } else { 0 };
    verify_growth(
        "ExchangeText",
        expected,
        check.game.continuous_effects.len(),
    )
}

fn verify_door(check: &EffectCheck, unlock: bool) -> Result<(), String> {
    let (Some((locked, unlocked)), [(gid, _)]) =
        (check.snap.state.doors, check.snap.state.affected.as_slice())
    else {
        return Ok(());
    };
    let (changing, before) = if unlock {
        (check.game.locked_doors(*gid).len(), locked)
    } else {
        (check.game.unlocked_doors(*gid).len(), unlocked)
    };
    if before > 0 && changing + 1 != before {
        let action = if unlock { "unlock" } else { "lock" };
        return Err(format!(
            "Door: room {gid} had {before} doors to {action}, has {changing} left"
        ));
    }
    Ok(())
}

fn verify_reveal_face_down(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck { game, snap, .. } = *check;
    let cards = snap
        .state
        .affected
        .iter()
        .filter(|(gid, _)| {
            snap.battlefield
                .get(gid)
                .is_some_and(|p| matches!(p.kind, ObjectKind::Card(_)))
        })
        .count();
    let revealed = game.log_events[snap.log_cursor..]
        .iter()
        .filter(|e| matches!(e, LogEvent::Reveal { .. }))
        .count();
    if revealed != cards {
        return Err(format!(
            "RevealFaceDown: revealed {revealed} of {cards} cards"
        ));
    }
    Ok(())
}

fn verify_note_card_name(check: &EffectCheck) -> Result<(), String> {
    if !check.snap.state.note_card {
        return Ok(());
    }
    let source = check.context.source_permanent();
    match check.game.battlefield.find(source) {
        Some(g) if g.state.noted_card.is_none() => {
            Err(format!("NoteCardName: {source} noted no card"))
        }
        _ => Ok(()),
    }
}

fn verify_reroll_stored_dice(check: &EffectCheck) -> Result<(), String> {
    let EffectCheck { game, snap, .. } = *check;
    let rerolled = game.log_events[snap.log_cursor..]
        .iter()
        .filter(|e| matches!(e, LogEvent::DieRoll { .. }))
        .count();
    if rerolled < snap.state.stored_dice {
        return Err(format!(
            "RerollStoredDice: {} stored dice, {rerolled} rerolled",
            snap.state.stored_dice
        ));
    }
    Ok(())
}

fn verify_flip_coin(check: &EffectCheck, player: &PlayerRef) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        ..
    } = *check;
    let flipper = game
        .eval_context_player(player, controller, context)
        .first()
        .copied()
        .unwrap_or(controller);
    let flipped = game.log_events[snap.log_cursor..]
        .iter()
        .any(|e| matches!(e, LogEvent::CoinFlip { seat, .. } if *seat == flipper));
    if !flipped {
        return Err(format!("FlipCoin: seat {flipper} flipped no coin"));
    }
    Ok(())
}

fn verify_roll_die(check: &EffectCheck, player: &PlayerRef, dice: &[u32]) -> Result<(), String> {
    let EffectCheck {
        game,
        controller,
        context,
        snap,
        ..
    } = *check;
    if dice.is_empty() {
        return Ok(());
    }
    let roller = game
        .eval_context_player(player, controller, context)
        .first()
        .copied()
        .unwrap_or(controller);
    let rolled = game.log_events[snap.log_cursor..]
        .iter()
        .any(|e| matches!(e, LogEvent::DieRoll { seat, .. } if *seat == roller));
    if !rolled {
        return Err(format!("RollDie: seat {roller} rolled no die"));
    }
    Ok(())
}

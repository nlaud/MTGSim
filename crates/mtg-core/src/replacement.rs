//! Implementation of Magic: The Gathering replacement and prevention effects (Rules 614-616).

use crate::catalog::TokenDef;
use crate::combat::CombatMove;
use crate::continuous::ContinuousEffectRecord;
use crate::decision::DecisionRequest;
use crate::decision::{Decision, DecisionError};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::object::{GroupId, ObjectState, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::Filter;
use mtg_ir::ability::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::EffectDuration;
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::replacement::{
    AsEntersChoice, DamageModification, DrawReplacementAction, LifeGainModification,
    ReplacementEffect, ReplacementKind,
};
use mtg_ir::trigger::{DamageTargetFilter, PlayerFilter, StepPattern};
use mtg_ir::zone::ZoneKind;

/// A registered continuous replacement or prevention effect record (Rules 614, 615).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplacementEffectRecord {
    pub id: u64,
    pub source: GroupId,
    pub source_name: String,
    pub controller: usize,
    pub effect: ReplacementEffect,
    pub duration: EffectDuration,
    /// For prevention shields that count down (e.g. "Prevent the next 3 damage").
    pub remaining_shield: Option<Qty>,
}

/// An in-flight event subject to replacement effects before it is committed to game state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingEvent {
    EntersBattlefield {
        object: GroupId,
        controller: usize,
        tapped: bool,
        counters: Vec<(CounterKind, Qty)>,
        as_enters_choice: Option<AsEntersChoice>,
        copy_of: Option<(
            mtg_ir::CopiableValues,
            Vec<mtg_ir::ContinuousModification>,
            Option<crate::copy::ArtSource>,
        )>,
    },
    ZoneChange {
        object: GroupId,
        from: ZoneId,
        to: ZoneId,
        qty: Qty,
    },
    Draw {
        player: usize,
        count: usize,
        step: Option<StepPattern>,
        action: Option<DrawReplacementAction>,
    },
    Damage {
        source: GroupId,
        target: TargetChoice,
        amount: Qty,
        is_combat: bool,
        /// How many identical objects of a pile take the damage, each of them the full amount.
        qty: Qty,
    },
    CreateTokens {
        seat: usize,
        definition: TokenDef,
        qty: Qty,
    },
    LifeGain {
        player: usize,
        amount: Qty,
    },
}

impl PendingEvent {
    /// Identifies the seat of the affected player or controller of the affected object (Rule 616.1).
    pub fn affected_player(&self, game: &Game) -> usize {
        match self {
            Self::EntersBattlefield { controller, .. } => *controller,
            Self::ZoneChange { object, .. } => game
                .battlefield
                .find(*object)
                .map(|g| game.effective_controller(g))
                .unwrap_or(0),
            Self::Draw { player, .. } => *player,
            Self::Damage { target, .. } => match target {
                TargetChoice::Player(p) => p.0,
                TargetChoice::Object(gid) => game
                    .battlefield
                    .find(*gid)
                    .map(|g| game.effective_controller(g))
                    .unwrap_or(0),
            },
            Self::CreateTokens { seat, .. } => *seat,
            Self::LifeGain { player, .. } => *player,
        }
    }

    /// Converts this pending event into a GameEvent for player decision requests.
    pub fn to_game_event(&self) -> GameEvent {
        match self {
            Self::EntersBattlefield { object, .. } => GameEvent {
                kind: GameEventKind::ZoneChange {
                    object: *object,
                    from: ZoneId::Stack,
                    to: ZoneId::Battlefield,
                },
                qty: Qty::ONE,
            },
            Self::ZoneChange {
                object,
                from,
                to,
                qty,
            } => GameEvent {
                kind: GameEventKind::ZoneChange {
                    object: *object,
                    from: *from,
                    to: *to,
                },
                qty: qty.clone(),
            },
            Self::Draw { player, .. } => GameEvent {
                kind: GameEventKind::DrawCard { player: *player },
                qty: Qty::ONE,
            },
            Self::Damage {
                source,
                target,
                amount,
                ..
            } => GameEvent {
                kind: GameEventKind::Damage {
                    source: *source,
                    target: *target,
                    amount: amount.clone(),
                },
                qty: Qty::ONE,
            },
            Self::CreateTokens {
                seat,
                definition: _,
                qty,
            } => GameEvent {
                kind: GameEventKind::TokenCreated {
                    object: GroupId(0),
                    player: *seat,
                },
                qty: qty.clone(),
            },
            Self::LifeGain { player, amount } => GameEvent {
                kind: GameEventKind::LifeChange {
                    player: *player,
                    delta: amount.to_i64().unwrap_or(0),
                },
                qty: Qty::ONE,
            },
        }
    }
}

/// An entering permanent that waits for its controller to choose what it copies (rule 614.12).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingEnterCopy {
    pub event: PendingEvent,
    pub exceptions: Vec<mtg_ir::ContinuousModification>,
    pub candidates: Vec<GroupId>,
}

/// State stored on the game while waiting for a player choice under Rule 616.1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingReplacementChoice {
    pub seat: usize,
    pub event: PendingEvent,
    pub candidate_ids: Vec<u64>,
    pub applied_ids: Vec<u64>,
}

/// Collects all active replacement effect records in the game.
pub fn collect_active_replacement_effects(
    game: &Game,
    _self_object: Option<(GroupId, &TokenDef)>,
) -> Vec<ReplacementEffectRecord> {
    let mut records = game.replacement_effects.clone();

    // Collect from permanents on the battlefield
    for group in &game.battlefield.groups {
        let chars = game.compute_characteristics(group);
        for (ab_index, ab) in chars.abilities.iter().enumerate() {
            if let Ability::Static(sa) = ab {
                if let Some(ref repl) = sa.replacement {
                    if let Some(ref cond) = sa.condition {
                        let mut temp_chars = std::collections::HashMap::new();
                        temp_chars.insert(group.id, chars.clone());
                        if !crate::layers::eval_condition(
                            cond,
                            chars.controller,
                            group.id,
                            &game.life_totals(),
                            &game.battlefield.groups,
                            &temp_chars,
                        ) {
                            continue;
                        }
                    }
                    records.push(ReplacementEffectRecord {
                        // Each ability of a permanent has an id of its own.
                        id: 10_000_000 + group.id.0 * 1000 + ab_index as u64,
                        source: group.id,
                        source_name: chars.name.clone(),
                        controller: chars.controller,
                        effect: repl.clone(),
                        duration: EffectDuration::WhileSourceOnBattlefield,
                        remaining_shield: None,
                    });
                }
            }
        }
    }

    records
}

/// Checks whether damage prevention is disabled by Rule 615.12 ("Damage can't be prevented").
pub fn is_damage_prevention_disabled(game: &Game) -> bool {
    let active = collect_active_replacement_effects(game, None);
    active
        .iter()
        .any(|r| matches!(r.effect.kind, ReplacementKind::DamageCantBePrevented))
}

/// Whether the condition a replacement effect carries holds, as in "if X is 2 or less, it
/// enters tapped". An X or a count that belongs to the entering permanent is read from it.
fn replacement_condition_holds(
    game: &Game,
    rec: &ReplacementEffectRecord,
    event: &PendingEvent,
    cond: &mtg_ir::Condition,
) -> bool {
    match (cond, event) {
        (
            mtg_ir::Condition::Compare { lhs, cmp, rhs },
            PendingEvent::EntersBattlefield { object, .. },
        ) => {
            let l = game.eval_enters_count(lhs, *object).to_i64().unwrap_or(0);
            let r = game.eval_enters_count(rhs, *object).to_i64().unwrap_or(0);
            cmp.compare_i64(l, r)
        }
        _ => game.evaluate_condition_from(
            cond,
            rec.controller,
            Some(rec.source),
            &crate::events::TriggerContext::default(),
        ),
    }
}

/// Evaluates whether a replacement effect record applies to a pending event (Rule 614).
pub fn replacement_applies_to_event(
    game: &Game,
    rec: &ReplacementEffectRecord,
    event: &PendingEvent,
) -> bool {
    if let Some(cond) = &rec.effect.condition
        && !replacement_condition_holds(game, rec, event, cond)
    {
        return false;
    }
    match (&rec.effect.kind, event) {
        (
            ReplacementKind::EntersTapped { filter },
            PendingEvent::EntersBattlefield {
                object,
                controller: _,
                ..
            },
        ) => {
            if rec.effect.is_self {
                *object == rec.source
            } else if let Some(f) = filter {
                if let Some(g) = game.battlefield.find(*object) {
                    let chars = game.compute_characteristics(g);
                    crate::layers::chars_match_filter(
                        &chars,
                        g,
                        f,
                        rec.source,
                        rec.controller,
                        &game.battlefield.groups,
                    )
                } else {
                    false
                }
            } else {
                true
            }
        }
        (
            ReplacementKind::EntersWithCounters { filter, .. },
            PendingEvent::EntersBattlefield {
                object,
                controller: _,
                ..
            },
        ) => {
            if rec.effect.is_self {
                *object == rec.source
            } else if let Some(f) = filter {
                if let Some(g) = game.battlefield.find(*object) {
                    let chars = game.compute_characteristics(g);
                    crate::layers::chars_match_filter(
                        &chars,
                        g,
                        f,
                        rec.source,
                        rec.controller,
                        &game.battlefield.groups,
                    )
                } else {
                    false
                }
            } else {
                true
            }
        }
        (
            ReplacementKind::AsEntersChoose { .. },
            PendingEvent::EntersBattlefield { object, .. },
        ) => rec.effect.is_self && *object == rec.source,
        (ReplacementKind::EntersAsCopy { .. }, PendingEvent::EntersBattlefield { object, .. }) => {
            rec.effect.is_self && *object == rec.source
        }
        (
            ReplacementKind::ZoneChange {
                filter, from, to, ..
            },
            PendingEvent::ZoneChange {
                object,
                from: ev_from,
                to: ev_to,
                ..
            },
        ) => {
            if let Some(from_zk) = from {
                if ev_from.kind() != *from_zk {
                    return false;
                }
            }
            if ev_to.kind() != *to {
                return false;
            }
            if rec.effect.is_self {
                *object == rec.source
            } else if let Some(f) = filter {
                if let Some(g) = game.battlefield.find(*object) {
                    let chars = game.compute_characteristics(g);
                    crate::layers::chars_match_filter(
                        &chars,
                        g,
                        f,
                        rec.source,
                        rec.controller,
                        &game.battlefield.groups,
                    )
                } else if let Some(snap) = game
                    .snapshot_object(*object, *ev_from)
                    .or_else(|| game.lki.get(*object).cloned())
                {
                    game.snapshot_matches_filter(&snap, f, rec.source, rec.controller)
                } else {
                    false
                }
            } else {
                true
            }
        }
        (
            ReplacementKind::Draw { player, step, .. },
            PendingEvent::Draw {
                player: ev_player,
                step: ev_step,
                ..
            },
        ) => {
            if !player_matches(rec.controller, player, *ev_player) {
                return false;
            }
            if let Some(req_step) = step {
                if ev_step.as_ref() != Some(req_step) {
                    return false;
                }
            }
            true
        }
        (
            ReplacementKind::Damage {
                source_filter,
                target_filter,
                is_combat,
                modification,
            },
            PendingEvent::Damage {
                source,
                target,
                is_combat: ev_combat,
                ..
            },
        ) => {
            if is_damage_prevention_disabled(game)
                && matches!(
                    modification,
                    DamageModification::PreventAll | DamageModification::PreventNext(_)
                )
            {
                return false;
            }
            if let Some(req_combat) = is_combat {
                if *req_combat != *ev_combat {
                    return false;
                }
            }
            if rec.effect.is_self && target_is_object(target, rec.source) {
                return true;
            }
            if let Some(f) = source_filter {
                if let Some(src_g) = game
                    .battlefield
                    .find(*source)
                    .or_else(|| game.stack.find(*source))
                {
                    let chars = game.compute_characteristics(src_g);
                    if !crate::layers::chars_match_filter(
                        &chars,
                        src_g,
                        f,
                        rec.source,
                        rec.controller,
                        &game.battlefield.groups,
                    ) {
                        return false;
                    }
                } else {
                    return false;
                }
            }
            if let Some(tf) = target_filter {
                match (tf, target) {
                    (DamageTargetFilter::Any, _) => true,
                    (DamageTargetFilter::Player(pf), TargetChoice::Player(p)) => {
                        player_matches(rec.controller, pf, p.0)
                    }
                    (DamageTargetFilter::Creature(opt_filter), TargetChoice::Object(gid)) => {
                        if let Some(g) = game.battlefield.find(*gid) {
                            let chars = game.compute_characteristics(g);
                            if !chars.card_types.contains(&mtg_ir::CardType::Creature) {
                                return false;
                            }
                            if let Some(f) = opt_filter {
                                crate::layers::chars_match_filter(
                                    &chars,
                                    g,
                                    f,
                                    rec.source,
                                    rec.controller,
                                    &game.battlefield.groups,
                                )
                            } else {
                                true
                            }
                        } else {
                            false
                        }
                    }
                    (DamageTargetFilter::Planeswalker, TargetChoice::Object(gid)) => {
                        if let Some(g) = game.battlefield.find(*gid) {
                            let chars = game.compute_characteristics(g);
                            chars.card_types.contains(&mtg_ir::CardType::Planeswalker)
                        } else {
                            false
                        }
                    }
                    (DamageTargetFilter::Battle, TargetChoice::Object(gid)) => {
                        if let Some(g) = game.battlefield.find(*gid) {
                            let chars = game.compute_characteristics(g);
                            chars.card_types.contains(&mtg_ir::CardType::Battle)
                        } else {
                            false
                        }
                    }
                    _ => false,
                }
            } else {
                true
            }
        }
        (
            ReplacementKind::TokenCreation { player, .. },
            PendingEvent::CreateTokens { seat, .. },
        ) => player_matches(rec.controller, player, *seat),
        (
            ReplacementKind::LifeGain { player, .. },
            PendingEvent::LifeGain {
                player: ev_player, ..
            },
        ) => player_matches(rec.controller, player, *ev_player),
        _ => false,
    }
}

fn target_is_object(target: &TargetChoice, gid: GroupId) -> bool {
    match target {
        TargetChoice::Object(id) => *id == gid,
        _ => false,
    }
}

fn player_matches(source_controller: usize, filter: &PlayerFilter, candidate_seat: usize) -> bool {
    match filter {
        PlayerFilter::You => candidate_seat == source_controller,
        PlayerFilter::Opponent => candidate_seat != source_controller,
        PlayerFilter::Any => true,
        PlayerFilter::Defending => true,
        PlayerFilter::Triggering => true,
        PlayerFilter::ControllerOf(_) => true,
    }
}

/// Applies a single chosen replacement effect to mutate the pending event (Rule 614.5).
pub fn apply_replacement_to_event(game: &mut Game, rec_id: u64, event: &mut PendingEvent) {
    let active = collect_active_replacement_effects(game, None);
    let Some(rec) = active.into_iter().find(|r| r.id == rec_id) else {
        return;
    };

    match (&rec.effect.kind, event) {
        (ReplacementKind::EntersTapped { .. }, PendingEvent::EntersBattlefield { tapped, .. }) => {
            *tapped = true;
        }
        (
            ReplacementKind::EntersWithCounters { counter, count, .. },
            PendingEvent::EntersBattlefield {
                counters, object, ..
            },
        ) => {
            let val = game.eval_enters_count(count, *object);
            counters.push((*counter, val));
        }
        (
            ReplacementKind::AsEntersChoose { choice },
            PendingEvent::EntersBattlefield {
                as_enters_choice, ..
            },
        ) => {
            *as_enters_choice = Some(*choice);
        }
        // What an entering permanent copies is chosen by its controller, not applied here
        // (see `apply_enters_battlefield_replacements`).
        (ReplacementKind::EntersAsCopy { .. }, PendingEvent::EntersBattlefield { .. }) => {}
        (
            ReplacementKind::ZoneChange { replacement_to, .. },
            PendingEvent::ZoneChange { object, to, .. },
        ) => {
            let owner = match *to {
                ZoneId::Graveyard(s) | ZoneId::Hand(s) | ZoneId::Library(s) => s,
                _ => game
                    .battlefield
                    .find(*object)
                    .or_else(|| game.stack.find(*object))
                    .map(|g| g.state.owner.0)
                    .or_else(|| game.lki.get(*object).map(|s| s.state.owner.0))
                    .unwrap_or(0),
            };
            *to = match replacement_to {
                ZoneKind::Exile => ZoneId::Exile,
                ZoneKind::Battlefield => ZoneId::Battlefield,
                ZoneKind::Graveyard => ZoneId::Graveyard(owner),
                ZoneKind::Hand => ZoneId::Hand(owner),
                ZoneKind::Library => ZoneId::Library(owner),
                ZoneKind::Command => ZoneId::Command,
                ZoneKind::Stack => ZoneId::Stack,
            };
        }
        (
            ReplacementKind::Draw { action, .. },
            PendingEvent::Draw {
                action: ev_action, ..
            },
        ) => {
            *ev_action = Some(*action);
        }
        (ReplacementKind::Damage { modification, .. }, PendingEvent::Damage { amount, .. }) => {
            match modification {
                DamageModification::Double => {
                    *amount = amount.clone() * Qty::from(2);
                }
                DamageModification::Add(val) => {
                    let add_amt = match val {
                        Value::Fixed(q) => q.clone(),
                        _ => Qty::from(game.eval_board_value(val, rec.controller, rec.source)),
                    };
                    *amount = amount.clone() + add_amt;
                }
                DamageModification::PreventAll => {
                    *amount = Qty::ZERO;
                }
                DamageModification::PreventNext(val) => {
                    let shield_cap = match val {
                        Value::Fixed(q) => q.clone(),
                        _ => Qty::from(game.eval_board_value(val, rec.controller, rec.source)),
                    };
                    // Check if shield record exists in game.replacement_effects
                    if let Some(r) = game.replacement_effects.iter_mut().find(|r| r.id == rec_id) {
                        let cur_shield = r.remaining_shield.clone().unwrap_or(shield_cap);
                        if *amount <= cur_shield {
                            r.remaining_shield = Some(&cur_shield - &*amount);
                            *amount = Qty::ZERO;
                        } else {
                            *amount = amount.clone() - cur_shield;
                            r.remaining_shield = Some(Qty::ZERO);
                        }
                    } else if *amount <= shield_cap {
                        *amount = Qty::ZERO;
                    } else {
                        *amount = amount.clone() - shield_cap;
                    }
                }
            }
        }
        (
            ReplacementKind::TokenCreation { multiplier, .. },
            PendingEvent::CreateTokens { qty, .. },
        ) => {
            *qty = qty.clone() * Qty::from(*multiplier as i64);
        }
        (ReplacementKind::LifeGain { modification, .. }, PendingEvent::LifeGain { amount, .. }) => {
            match modification {
                LifeGainModification::Add(val) => {
                    let add_amt = match val {
                        Value::Fixed(q) => q.clone(),
                        _ => Qty::from(game.eval_board_value(val, rec.controller, rec.source)),
                    };
                    *amount = amount.clone() + add_amt;
                }
                LifeGainModification::Double => {
                    *amount = amount.clone() * Qty::from(2);
                }
            }
        }
        _ => {}
    }
}

/// Runs the Rule 616.1 replacement loop on a pending event until either it completes or requires a player choice.
pub fn apply_replacement_chain(
    game: &mut Game,
    mut event: PendingEvent,
    mut applied_ids: Vec<u64>,
) -> Result<PendingEvent, Box<PendingReplacementChoice>> {
    loop {
        let active = collect_active_replacement_effects(game, None);
        let candidates: Vec<ReplacementEffectRecord> = active
            .into_iter()
            .filter(|r| {
                !applied_ids.contains(&r.id) && replacement_applies_to_event(game, r, &event)
            })
            .collect();

        if candidates.is_empty() {
            return Ok(event);
        }

        // Rule 616.1a: Self-replacement effects must be applied before other replacement effects.
        let self_candidates: Vec<ReplacementEffectRecord> = candidates
            .iter()
            .filter(|c| c.effect.is_self)
            .cloned()
            .collect();

        let viable_candidates = if !self_candidates.is_empty() {
            self_candidates
        } else {
            candidates
        };

        if viable_candidates.len() == 1 {
            let chosen = &viable_candidates[0];
            applied_ids.push(chosen.id);
            apply_replacement_to_event(game, chosen.id, &mut event);
        } else {
            // Rule 616.1: Affected player chooses which replacement effect to apply.
            let seat = event.affected_player(game);
            return Err(Box::new(PendingReplacementChoice {
                seat,
                event,
                candidate_ids: viable_candidates.iter().map(|c| c.id).collect(),
                applied_ids,
            }));
        }
    }
}

impl Game {
    /// Applies replacement effects (Rule 616.1) to an event and executes the final result.
    pub fn apply_and_execute_event(&mut self, event: PendingEvent) {
        match apply_replacement_chain(self, event, Vec::new()) {
            Ok(final_ev) => {
                self.execute_final_event(final_ev);
            }
            Err(pending_choice) => {
                let active = collect_active_replacement_effects(self, None);
                let options = pending_choice
                    .candidate_ids
                    .iter()
                    .map(|&cid| {
                        let rec = active.iter().find(|r| r.id == cid);
                        crate::decision::ReplacementOption {
                            effect_id: cid,
                            description: rec
                                .map(|r| format!("{:?}", r.effect.kind))
                                .unwrap_or_default(),
                            source_name: rec.map(|r| r.source_name.clone()).unwrap_or_default(),
                        }
                    })
                    .collect();
                let seat = pending_choice.seat;
                let game_ev = pending_choice.event.to_game_event();
                self.pending_replacement = Some(*pending_choice);
                self.pending_request = Some(DecisionRequest::ChooseReplacement {
                    seat,
                    event: game_ev,
                    options,
                });
            }
        }
    }

    /// Executes an event after all applicable replacement effects have been applied.
    pub fn execute_final_event(&mut self, event: PendingEvent) {
        // A commander that would go to a hand or library may go to the command zone instead
        // (rule 903.9b), which its owner chooses first.
        if let Some(event) = self.intercept_commander_zone_change(event) {
            self.execute_final_event_inner(event);
        }
    }

    /// Executes an event without asking about the command zone again.
    pub(crate) fn execute_final_event_inner(&mut self, event: PendingEvent) {
        match event {
            PendingEvent::EntersBattlefield {
                object,
                controller,
                tapped,
                counters,
                copy_of,
                ..
            } => {
                if let Some((copiable, exceptions, art)) = copy_of {
                    let eid = self.gen_effect_id();
                    let ts = self.gen_timestamp();
                    self.continuous_effects.push(ContinuousEffectRecord {
                        id: eid,
                        timestamp: ts,
                        source: object,
                        controller,
                        duration: mtg_ir::continuous::EffectDuration::WhileSourceOnBattlefield,
                        modification: mtg_ir::continuous::ContinuousModification::Copy {
                            values: Box::new(copiable),
                            exceptions,
                        },
                        filter: None,
                        condition: None,
                    });
                    if let Some(art) = art {
                        self.copy_art.push((eid, art));
                    }
                    self.modify_battlefield_state(object, &Qty::ONE, |state| {
                        state.applied_effects.push(eid);
                    });
                    self.bump_characteristics_generation();
                }
                if tapped {
                    self.modify_battlefield_state(object, &Qty::ONE, |state| {
                        state.tapped = true;
                    });
                }
                for (counter_kind, count) in counters {
                    self.modify_battlefield_state(object, &Qty::ONE, |state| {
                        let cur = state
                            .counters
                            .get(&counter_kind)
                            .cloned()
                            .unwrap_or(Qty::ZERO);
                        state.counters.insert(counter_kind, &cur + &count);
                    });
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::Counters {
                            object,
                            counter: counter_kind,
                            count: count.clone(),
                        },
                        qty: Qty::ONE,
                    });
                }
            }
            PendingEvent::ZoneChange {
                object,
                from,
                to,
                qty,
            } => {
                let moved_group = match from {
                    ZoneId::Battlefield => {
                        let new_split_id = self.gen_group_id();
                        let g = self.battlefield.split_off(object, &qty, new_split_id);
                        if g.is_some() {
                            self.bump_characteristics_generation();
                            self.move_combat_members(object, CombatMove::Left(new_split_id), &qty);
                        }
                        g
                    }
                    ZoneId::Stack => {
                        let pos = self.stack.runs.iter().position(|r| r.id == object);
                        pos.map(|i| self.stack.runs.remove(i))
                    }
                    ZoneId::Hand(s) => {
                        let new_split_id = self.gen_group_id();
                        self.players[s].hand.split_off(object, &qty, new_split_id)
                    }
                    ZoneId::Graveyard(s) => {
                        let new_split_id = self.gen_group_id();
                        self.players[s]
                            .graveyard
                            .split_off(object, &qty, new_split_id)
                    }
                    ZoneId::Library(s) => {
                        let new_split_id = self.gen_group_id();
                        self.players[s]
                            .library
                            .split_off(object, &qty, new_split_id)
                    }
                    ZoneId::Exile => {
                        let new_split_id = self.gen_group_id();
                        self.exile.split_off(object, &qty, new_split_id)
                    }
                    ZoneId::Command => {
                        let new_split_id = self.gen_group_id();
                        self.command.split_off(object, &qty, new_split_id)
                    }
                };

                if let Some(mut group) = moved_group {
                    // What moves is a new object with no memory of its old zone (rule 400.7),
                    // except a permanent spell that becomes a permanent as it resolves.
                    if !(from == ZoneId::Stack && to == ZoneId::Battlefield) {
                        group.state.become_new_object();
                    }
                    let mut landed: Option<GroupId> = None;
                    let mut saga_entered: Option<GroupId> = None;
                    match to {
                        ZoneId::Exile => {
                            let exile_gid = self.gen_group_id();
                            landed =
                                Some(self.exile.insert(group.state, group.qty, false, exile_gid));
                        }
                        ZoneId::Command => {
                            let command_gid = self.gen_group_id();
                            landed = Some(self.command.insert(
                                group.state,
                                group.qty,
                                false,
                                command_gid,
                            ));
                        }
                        ZoneId::Graveyard(owner) => {
                            self.players[owner].graveyard.push_top(group);
                            landed = self.players[owner].graveyard.runs.first().map(|r| r.id);
                        }
                        ZoneId::Hand(owner) => {
                            let new_gid = self.gen_group_id();
                            landed = Some(self.players[owner].hand.insert(
                                group.state,
                                group.qty,
                                false,
                                new_gid,
                            ));
                        }
                        ZoneId::Library(owner) => {
                            self.players[owner].library.push_top(group);
                            landed = self.players[owner].library.runs.first().map(|r| r.id);
                        }
                        ZoneId::Battlefield => {
                            let ctrl = group.state.controller.0;
                            // Rule 400.4a: an instant or sorcery card that would enter the
                            // battlefield remains in its previous zone.
                            let cannot_enter = from != ZoneId::Stack
                                && self.card_cannot_enter_battlefield(&group.state);
                            if self.players[ctrl].lost || cannot_enter {
                                // Rule 800.4b: If it would be put onto the battlefield or stack from a zone, it remains in that zone.
                                match from {
                                    ZoneId::Battlefield => {
                                        self.battlefield.insert(
                                            group.state,
                                            group.qty,
                                            false,
                                            object,
                                        );
                                    }
                                    ZoneId::Stack => {
                                        self.stack.push_top(group);
                                    }
                                    ZoneId::Hand(s) => {
                                        self.players[s].hand.insert(
                                            group.state,
                                            group.qty,
                                            false,
                                            object,
                                        );
                                    }
                                    ZoneId::Graveyard(s) => {
                                        self.players[s].graveyard.push_top(group);
                                    }
                                    ZoneId::Library(s) => {
                                        self.players[s].library.push_top(group);
                                    }
                                    ZoneId::Exile => {
                                        self.exile.insert(group.state, group.qty, false, object);
                                    }
                                    ZoneId::Command => {
                                        self.command.insert(group.state, group.qty, false, object);
                                    }
                                }
                                return;
                            }
                            // A permanent that arrives is a new object, which has not been under
                            // its controller's control since the turn began (rule 302.6).
                            group.state.summoning_sick = true;
                            group.state.tapped = false;
                            let is_saga = self.prepare_entering_state(&mut group.state, ctrl);
                            let new_gid = self.gen_group_id();
                            let actual_gid =
                                self.battlefield
                                    .insert(group.state, group.qty, false, new_gid);
                            self.bump_characteristics_generation();
                            landed = Some(actual_gid);
                            self.apply_enters_battlefield_replacements(actual_gid, ctrl);
                            if is_saga {
                                saga_entered = Some(actual_gid);
                            }
                        }
                        _ => {}
                    }
                    if let Some(group) = landed {
                        self.lki.record_move(object, to, group);
                    }
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::ZoneChange { object, from, to },
                        qty,
                    });
                    if let Some(saga) = saga_entered {
                        self.push_first_saga_chapter(saga);
                    }
                }
            }
            PendingEvent::Draw {
                player,
                count,
                action,
                ..
            } => match action {
                None => self.raw_draw_cards(player, count),
                Some(DrawReplacementAction::Skip) => {
                    // Draw skipped
                }
                Some(DrawReplacementAction::ExileTopCard) => {
                    let mut next_gid = self.next_group_id;
                    let cards = self.players[player].library.pop_top(count, || {
                        let id = GroupId(next_gid);
                        next_gid += 1;
                        id
                    });
                    self.next_group_id = next_gid;
                    for g in cards {
                        let gid = self.gen_group_id();
                        self.exile.insert(g.state, g.qty, false, gid);
                    }
                }
            },
            PendingEvent::Damage {
                source,
                target,
                amount,
                qty,
                is_combat,
            } => {
                if amount > Qty::ZERO {
                    // A shield counter is removed instead of the permanent being dealt damage.
                    if let TargetChoice::Object(gid) = target
                        && self.consume_shield_counter(gid)
                    {
                        return;
                    }
                    match target {
                        TargetChoice::Player(p) => {
                            self.players[p.0].life -= &amount;
                            if is_combat {
                                self.record_commander_damage(source, p.0, &amount);
                            }
                            self.game_events.push(GameEvent {
                                kind: GameEventKind::Damage {
                                    source,
                                    target,
                                    amount,
                                },
                                qty: Qty::ONE,
                            });
                        }
                        TargetChoice::Object(gid) => {
                            let dmg = amount.to_i64().unwrap_or(0) as i32;
                            let (is_planeswalker, is_battle) = self
                                .battlefield
                                .find(gid)
                                .map(|g| {
                                    let chars = self.compute_characteristics(g);
                                    (
                                        chars.card_types.contains(&CardType::Planeswalker),
                                        chars.card_types.contains(&CardType::Battle),
                                    )
                                })
                                .unwrap_or((false, false));

                            let modified = if is_planeswalker {
                                self.modify_battlefield_state(gid, &qty, |state| {
                                    let current = state
                                        .counters
                                        .get(&CounterKind::Loyalty)
                                        .cloned()
                                        .unwrap_or(Qty::ZERO);
                                    let remove = current.clone().min(Qty::Small(dmg as i64));
                                    state
                                        .counters
                                        .insert(CounterKind::Loyalty, &current - &remove);
                                })
                            } else if is_battle {
                                self.modify_battlefield_state(gid, &qty, |state| {
                                    let current = state
                                        .counters
                                        .get(&CounterKind::Defense)
                                        .cloned()
                                        .unwrap_or(Qty::ZERO);
                                    let remove = current.clone().min(Qty::Small(dmg as i64));
                                    state
                                        .counters
                                        .insert(CounterKind::Defense, &current - &remove);
                                })
                            } else {
                                self.modify_battlefield_state(gid, &qty, |state| {
                                    state.marked_damage += dmg;
                                })
                            };

                            if modified.is_some() {
                                self.game_events.push(GameEvent {
                                    kind: GameEventKind::Damage {
                                        source,
                                        target,
                                        amount,
                                    },
                                    qty,
                                });
                            }
                        }
                    }
                }
            }
            PendingEvent::CreateTokens {
                seat,
                definition,
                qty,
            } => {
                // Rule 800.4b & Rule 111.1: Creating no tokens, or creating tokens for a player who left, makes nothing.
                if !qty.is_positive() || self.players[seat].lost {
                    return;
                }
                // A token is summoning sick like any permanent that just arrived (rule 302.6).
                let state = ObjectState::new_token(definition.clone(), PlayerId(seat));
                let gid = self.gen_group_id();
                let actual_gid = self.battlefield.insert(state, qty.clone(), false, gid);
                self.bump_characteristics_generation();
                self.apply_enters_battlefield_replacements(actual_gid, seat);
                self.log_events.push(LogEvent::CreateTokens {
                    seat,
                    name: definition.name,
                    qty: qty.clone(),
                });
                self.game_events.push(GameEvent {
                    kind: GameEventKind::TokenCreated {
                        object: actual_gid,
                        player: seat,
                    },
                    qty: qty.clone(),
                });
                // A token enters the battlefield from outside every zone (rule 111.1).
                self.game_events.push(GameEvent {
                    kind: GameEventKind::ZoneChange {
                        object: actual_gid,
                        from: ZoneId::Command,
                        to: ZoneId::Battlefield,
                    },
                    qty,
                });
            }
            PendingEvent::LifeGain { player, amount } => {
                self.players[player].life += &amount;
                self.game_events.push(GameEvent {
                    kind: GameEventKind::LifeChange {
                        player,
                        delta: amount.to_i64().unwrap_or(0),
                    },
                    qty: Qty::ONE,
                });
            }
        }
    }

    /// The number of counters a permanent enters with: a fixed number, or one that depends on
    /// X, the spells cast this turn, or the permanents on the battlefield (rule 614.1c).
    pub(crate) fn eval_enters_count(&self, value: &Value, object: GroupId) -> Qty {
        match value {
            Value::Fixed(q) => q.clone(),
            Value::X => self
                .battlefield
                .find(object)
                .and_then(|g| g.state.x_value.clone())
                .unwrap_or(Qty::ZERO),
            Value::OtherSpellsCastThisTurn => self.other_spells_cast_this_turn(),
            Value::CardsDrawnThisTurn(player) => {
                let controller = self
                    .battlefield
                    .find(object)
                    .map_or(0, |g| g.state.controller.0);
                self.most_cards_drawn_this_turn(player, controller)
            }
            Value::GreatestPower(filter) => {
                let controller = self
                    .battlefield
                    .find(object)
                    .map_or(0, |g| g.state.controller.0);
                self.greatest_power(filter, controller, object)
            }
            Value::CountMatching(filter) => {
                let controller = self
                    .battlefield
                    .find(object)
                    .map_or(0, |g| g.state.controller.0);
                self.count_matching(filter, controller, object)
            }
            Value::Sum(a, b) => {
                &self.eval_enters_count(a, object) + &self.eval_enters_count(b, object)
            }
            Value::Product(a, b) => {
                &self.eval_enters_count(a, object) * &self.eval_enters_count(b, object)
            }
            Value::Difference(a, b) => {
                let diff = &self.eval_enters_count(a, object) - &self.eval_enters_count(b, object);
                if diff < Qty::ZERO { Qty::ZERO } else { diff }
            }
            Value::EventAmount | Value::Property { .. } | Value::Count(_) => Qty::ONE,
        }
    }

    /// Evaluates entering-the-battlefield replacement effects (enters tapped, enters with counters, etc.)
    pub fn apply_enters_battlefield_replacements(&mut self, gid: GroupId, controller: usize) {
        let mut ev = PendingEvent::EntersBattlefield {
            object: gid,
            controller,
            tapped: false,
            counters: Vec::new(),
            as_enters_choice: None,
            copy_of: None,
        };

        let active = collect_active_replacement_effects(self, None);

        let mut copy_choice = None;
        for r in active {
            if replacement_applies_to_event(self, &r, &ev) {
                if let ReplacementKind::EntersAsCopy { filter, exceptions } = &r.effect.kind {
                    copy_choice = Some((filter.clone(), exceptions.clone()));
                    continue;
                }
                apply_replacement_to_event(self, r.id, &mut ev);
            }
        }

        // "You may have this enter as a copy of a permanent": its controller chooses which
        // one, or declines (rule 614.12).
        if let Some((filter, exceptions)) = copy_choice {
            let candidates = self.enter_copy_candidates(gid, controller, filter.as_ref());
            if !candidates.is_empty() {
                let asker = self
                    .battlefield
                    .find(gid)
                    .map(|g| self.enters_as_copy_asker(&g.state))
                    .unwrap_or_default();
                self.pending_request = Some(DecisionRequest::ChooseCopy {
                    seat: controller,
                    object: gid,
                    candidates: candidates.clone(),
                    source_name: asker.source_name,
                    text: asker.text,
                });
                self.pending_enter_copy = Some(PendingEnterCopy {
                    event: ev,
                    exceptions,
                    candidates,
                });
                return;
            }
        }

        self.execute_final_event(ev);
    }

    /// The permanents an entering permanent may copy.
    fn enter_copy_candidates(
        &self,
        entering: GroupId,
        controller: usize,
        filter: Option<&Filter>,
    ) -> Vec<GroupId> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| g.id != entering)
            .filter(|g| match filter {
                Some(f) => {
                    let chars = self.compute_characteristics(g);
                    crate::layers::chars_match_filter(
                        &chars,
                        g,
                        f,
                        g.id,
                        controller,
                        &self.battlefield.groups,
                    )
                }
                None => true,
            })
            .map(|g| g.id)
            .collect()
    }

    /// Finishes an entering permanent once its controller has said what it copies.
    pub(crate) fn finish_enter_copy(
        &mut self,
        choice: Option<GroupId>,
    ) -> Result<(), crate::decision::DecisionError> {
        let pending = self.pending_enter_copy.take().ok_or_else(|| {
            crate::decision::DecisionError::InvalidDecision("No copy choice is pending".into())
        })?;
        let mut ev = pending.event;
        if let Some(chosen) = choice {
            if !pending.candidates.contains(&chosen) {
                let back = PendingEnterCopy {
                    event: ev,
                    exceptions: pending.exceptions,
                    candidates: pending.candidates,
                };
                self.pending_enter_copy = Some(back);
                return Err(crate::decision::DecisionError::InvalidDecision(
                    "That permanent cannot be copied".into(),
                ));
            }
            let art = self.art_source_of_object(chosen);
            if let (Some(copiable), PendingEvent::EntersBattlefield { copy_of, .. }) =
                (self.copiable_values_of(chosen), &mut ev)
            {
                *copy_of = Some((copiable, pending.exceptions, art));
            }
        }
        self.execute_final_event(ev);
        self.pending_request = None;
        // The spell that made the permanent has resolved, so its controller gets priority.
        self.priority_player = Some(self.active_player);
        self.consecutive_passes = 0;
        Ok(())
    }
}

impl Game {
    pub(crate) fn apply_choose_replacement(
        &mut self,
        option_index: usize,
    ) -> Result<(), DecisionError> {
        let Some(pending) = self.pending_replacement.take() else {
            return Err(DecisionError::InvalidDecision(
                "No pending replacement choice".to_string(),
            ));
        };
        if option_index >= pending.candidate_ids.len() {
            self.pending_replacement = Some(pending);
            return Err(DecisionError::InvalidReplacementChoice);
        }
        let chosen_id = pending.candidate_ids[option_index];
        let mut applied_ids = pending.applied_ids;
        applied_ids.push(chosen_id);
        let mut ev = pending.event;
        crate::replacement::apply_replacement_to_event(self, chosen_id, &mut ev);

        match crate::replacement::apply_replacement_chain(self, ev, applied_ids) {
            Ok(final_ev) => {
                self.execute_final_event(final_ev);
                self.pending_request = None;
                self.decision_log
                    .push(Decision::ChooseReplacement { option_index });
                Ok(())
            }
            Err(next_choice) => {
                let active = crate::replacement::collect_active_replacement_effects(self, None);
                let options = next_choice
                    .candidate_ids
                    .iter()
                    .map(|&cid| {
                        let rec = active.iter().find(|r| r.id == cid);
                        crate::decision::ReplacementOption {
                            effect_id: cid,
                            description: rec
                                .map(|r| format!("{:?}", r.effect.kind))
                                .unwrap_or_default(),
                            source_name: rec.map(|r| r.source_name.clone()).unwrap_or_default(),
                        }
                    })
                    .collect();
                let seat = next_choice.seat;
                let game_ev = next_choice.event.to_game_event();
                self.pending_replacement = Some(*next_choice);
                self.pending_request = Some(DecisionRequest::ChooseReplacement {
                    seat,
                    event: game_ev,
                    options,
                });
                self.decision_log
                    .push(Decision::ChooseReplacement { option_index });
                Ok(())
            }
        }
    }
}

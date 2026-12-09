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
        /// What the controller chose for `as_enters_choice` (rule 607.2d).
        chosen: Option<mtg_ir::ChosenValue>,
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
    /// Counters an effect puts on a permanent (rule 614.16).
    PutCounters {
        object: GroupId,
        controller: usize,
        counter: CounterKind,
        count: Qty,
        qty: Qty,
    },
    /// A mana ability resolves and adds mana (rules 106.6a and 106.12b).
    ManaProduced {
        seat: usize,
        source: GroupId,
        /// How many permanents were tapped for it; none when the cost has no tap symbol.
        tapped: Qty,
        mana: Vec<ProducedMana>,
        snow: Qty,
    },
}

/// Mana that a mana ability adds, with the limit on how it can be spent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProducedMana {
    pub color: mtg_ir::mana::ManaColor,
    pub qty: Qty,
    pub restriction: Option<mtg_ir::mana_production::ManaRestriction>,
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
            Self::PutCounters { controller, .. } => *controller,
            Self::ManaProduced { seat, .. } => *seat,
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
                    excess: Qty::ZERO,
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
            Self::PutCounters {
                object,
                counter,
                count,
                qty,
                ..
            } => GameEvent {
                kind: GameEventKind::Counters {
                    object: *object,
                    counter: *counter,
                    count: count.clone(),
                },
                qty: qty.clone(),
            },
            Self::ManaProduced {
                seat,
                source,
                tapped,
                ..
            } => GameEvent {
                kind: GameEventKind::TappedForMana {
                    object: *source,
                    player: *seat,
                },
                qty: tapped.clone(),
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
    /// The values its controller may choose for an "as this enters, choose" ability instead of
    /// a copy (rule 607.2d). Empty while it chooses what to copy.
    pub choice_options: Vec<mtg_ir::ChosenValue>,
    /// Counters an earlier copy effect's exception puts on it, lost if another copy effect
    /// follows (rule 707.9e).
    pub held_counters: Vec<(mtg_ir::obj_ref::CounterKind, mtg_ir::Value)>,
    /// The linked triggered abilities of an earlier copy effect, lost if another follows.
    pub held_linked: Vec<mtg_ir::ContinuousModification>,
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
                            game.monarch,
                            game.initiative,
                            &game.battlefield.groups,
                            &temp_chars,
                        ) {
                            continue;
                        }
                    }
                    records.push(ReplacementEffectRecord {
                        // Each ability of a permanent has an id of its own.
                        id: STATIC_REPLACEMENT_IDS + group.id.0 * 1000 + ab_index as u64,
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

/// The object that granted the ability a static replacement effect comes from, when another
/// object granted it.
fn replacement_granter(game: &Game, rec: &ReplacementEffectRecord) -> Option<GroupId> {
    let index = rec.id.checked_sub(STATIC_REPLACEMENT_IDS)? % 1000;
    let group = game.battlefield.find(rec.source)?;
    game.compute_characteristics(group)
        .ability_granter(usize::try_from(index).ok()?)
        .filter(|granter| *granter != rec.source)
}

fn replacement_copy_link(game: &Game, rec: &ReplacementEffectRecord) -> Option<u64> {
    let index = rec.id.checked_sub(STATIC_REPLACEMENT_IDS)? % 1000;
    let group = game.battlefield.find(rec.source)?;
    game.compute_characteristics(group)
        .ability_copy(usize::try_from(index).ok()?)
}

/// How often a replacement effect can apply to one event: once for each permanent of the pile
/// that has it, as each of them has an effect of its own (rule 614.5). An effect about its own
/// permanent, or one that changes nothing more the second time, applies once.
pub(crate) fn replacement_copies(game: &Game, rec: &ReplacementEffectRecord) -> usize {
    let about_itself = |filter: &Option<Filter>| matches!(filter, Some(Filter::SelfRef));
    let stacks = !rec.effect.is_self
        && match &rec.effect.kind {
            ReplacementKind::EntersWithCounters { filter, .. } => {
                filter.is_some() && !about_itself(filter)
            }
            ReplacementKind::Damage {
                source_filter,
                target_filter,
                ..
            } => {
                !about_itself(source_filter)
                    && !matches!(
                        target_filter,
                        Some(DamageTargetFilter::Creature(Some(Filter::SelfRef)))
                    )
            }
            ReplacementKind::TokenCreation { .. }
            | ReplacementKind::LifeGain { .. }
            | ReplacementKind::Counters { .. }
            | ReplacementKind::DieRoll { .. }
            | ReplacementKind::ManaProduction { .. } => true,
            _ => false,
        };
    if !stacks || rec.id < STATIC_REPLACEMENT_IDS {
        return 1;
    }
    game.battlefield
        .find(rec.source)
        .map_or(1, |g| g.copies() as usize)
        .min(MAX_REPLACEMENT_COPIES)
}

/// Most copies of one replacement effect that apply to an event. They apply one at a time, so a
/// pile of millions would never finish.
const MAX_REPLACEMENT_COPIES: usize = 1024;

/// The ids of effects that come from static abilities start here.
const STATIC_REPLACEMENT_IDS: u64 = 10_000_000;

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
                object, controller, ..
            },
        ) => {
            if rec.effect.is_self {
                *object == rec.source
            } else if *object == rec.source {
                // The effect of a permanent that is not about itself does not affect that
                // permanent as it enters: it was not on the battlefield yet (rule 614.12).
                false
            } else if let Some(f) = filter {
                if let Some(g) = game.battlefield.find(*object) {
                    // The permanent enters under the control the event says (rule 614.12).
                    let mut chars = game.compute_characteristics(g);
                    chars.controller = *controller;
                    game.chars_match(&chars, g, f, rec.source, rec.controller)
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
                object, controller, ..
            },
        ) => {
            if rec.effect.is_self {
                *object == rec.source
            } else if *object == rec.source {
                // The effect of a permanent that is not about itself does not affect that
                // permanent as it enters: it was not on the battlefield yet (rule 614.12).
                false
            } else if let Some(f) = filter {
                if let Some(g) = game.battlefield.find(*object) {
                    // The permanent enters under the control the event says (rule 614.12).
                    let mut chars = game.compute_characteristics(g);
                    chars.controller = *controller;
                    game.chars_match(&chars, g, f, rec.source, rec.controller)
                } else {
                    false
                }
            } else {
                true
            }
        }
        (
            ReplacementKind::EntersUnderControl { filter, from },
            PendingEvent::EntersBattlefield {
                object, controller, ..
            },
        ) => {
            if !player_matches(rec.controller, from, *controller) {
                return false;
            }
            match filter {
                Some(f) => game.battlefield.find(*object).is_some_and(|g| {
                    let mut chars = game.compute_characteristics(g);
                    chars.controller = *controller;
                    game.chars_match(&chars, g, f, rec.source, rec.controller)
                }),
                None => true,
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
            } else if *object == rec.source {
                // The effect of a permanent that is not about itself does not affect that
                // permanent as it enters: it was not on the battlefield yet (rule 614.12).
                false
            } else if let Some(f) = filter {
                if let Some(g) = game.battlefield.find(*object) {
                    game.matches_static_ability_filter(g, f, rec.source, rec.controller)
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
                    DamageModification::PreventAll
                        | DamageModification::PreventAllThenGainLife
                        | DamageModification::PreventNext(_)
                )
            {
                return false;
            }
            if let Some(req_combat) = is_combat {
                if *req_combat != *ev_combat {
                    return false;
                }
            }
            // A shield that is used up or has nothing left prevents nothing (rule 609.7b).
            if matches!(
                modification,
                DamageModification::PreventAll | DamageModification::PreventNext(_)
            ) && rec.remaining_shield.as_ref() == Some(&Qty::ZERO)
                && game.shield_sources.iter().any(|(id, _)| *id == rec.id)
            {
                return false;
            }
            // A shield for a source its controller chose applies only to that source
            // (rule 609.7a). A permanent spell and the permanent it becomes are one source.
            if let Some((_, chosen)) = game.shield_sources.iter().find(|(id, _)| *id == rec.id)
                && *source != chosen.group
            {
                return false;
            }
            // A shield made for one of several creatures protects only that creature (rule 615.11).
            if let Some((_, protected)) = game.shield_targets.iter().find(|(id, _)| *id == rec.id)
                && !target_is_object(target, *protected)
            {
                return false;
            }
            if rec.effect.is_self {
                return target_is_object(target, rec.source);
            }
            if let Some(f) = source_filter {
                // The source may be a permanent or a spell on the stack (rule 609.7c).
                if let Some(src_g) = game
                    .battlefield
                    .find(*source)
                    .or_else(|| game.stack.find(*source))
                {
                    let chars = game.compute_characteristics(src_g);
                    if !game.chars_match(&chars, src_g, f, rec.source, rec.controller) {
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
                                game.matches_static_ability_filter(g, f, rec.source, rec.controller)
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
        (
            ReplacementKind::Counters { player, .. },
            PendingEvent::PutCounters { controller, .. },
        ) => player_matches(rec.controller, player, *controller),
        (
            ReplacementKind::Counters { player, .. },
            PendingEvent::EntersBattlefield {
                controller,
                counters,
                ..
            },
        ) => !counters.is_empty() && player_matches(rec.controller, player, *controller),
        (
            ReplacementKind::ManaProduction { player, filter, .. },
            PendingEvent::ManaProduced {
                seat,
                source,
                tapped,
                ..
            },
        ) => {
            tapped.is_positive()
                && player_matches(rec.controller, player, *seat)
                && filter.as_ref().is_none_or(|f| {
                    game.battlefield
                        .find(*source)
                        .is_some_and(|g| game.state_matches_filter(&g.state, f, rec.controller))
                })
        }
        _ => false,
    }
}

fn change_counter_count(
    count: &Qty,
    modification: mtg_ir::replacement::CounterModification,
) -> Qty {
    match modification {
        mtg_ir::replacement::CounterModification::Add { amount } => {
            count.clone() + Qty::from(amount as i64)
        }
        mtg_ir::replacement::CounterModification::Double => count.clone() * Qty::from(2),
    }
}

fn target_is_object(target: &TargetChoice, gid: GroupId) -> bool {
    match target {
        TargetChoice::Object(id) => *id == gid,
        _ => false,
    }
}

pub(crate) fn player_filter_matches(
    source_controller: usize,
    filter: &PlayerFilter,
    candidate_seat: usize,
) -> bool {
    player_matches(source_controller, filter, candidate_seat)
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

/// A short phrase for what a replacement or prevention effect does, for the player who orders
/// the effects (rule 616.1).
fn describe_replacement(kind: &ReplacementKind) -> String {
    match kind {
        ReplacementKind::EntersTapped { .. } => "Permanents enter tapped".into(),
        ReplacementKind::EntersWithCounters { .. } => "Permanents enter with counters".into(),
        ReplacementKind::AsEntersChoose { .. } => "A choice as the permanent enters".into(),
        ReplacementKind::EntersAsCopy { .. } => "The permanent enters as a copy".into(),
        ReplacementKind::EntersUnderControl { .. } => {
            "The permanent enters under another player's control".into()
        }
        ReplacementKind::ZoneChange { .. } => "The object goes to another zone instead".into(),
        ReplacementKind::Draw { .. } => "A draw is replaced".into(),
        ReplacementKind::Damage { modification, .. } => match modification {
            DamageModification::Double => "The damage is doubled".into(),
            DamageModification::Add(_) => "The damage is increased".into(),
            DamageModification::PreventAll | DamageModification::PreventAllThenGainLife => {
                "All of the damage is prevented".into()
            }
            DamageModification::RedirectToSource => "The damage is dealt to another object".into(),
            DamageModification::PreventNext(_) => "Some of the damage is prevented".into(),
            DamageModification::Reduce(_) => "Some of the damage is prevented".into(),
        },
        ReplacementKind::DamageCantBePrevented => "The damage can't be prevented".into(),
        ReplacementKind::TokenCreation { .. } => "More tokens are created".into(),
        ReplacementKind::ManaProduction { .. } => "More mana is produced".into(),
        ReplacementKind::LifeGain { .. } => "The life gained changes".into(),
        ReplacementKind::Counters { .. } => "The number of counters changes".into(),
        ReplacementKind::CantHappen { .. } => "Something can't happen".into(),
        ReplacementKind::PayLifeExileTop { .. } => "Life is not paid".into(),
        ReplacementKind::AsTurnedFaceUp { .. } => "Counters as it is turned face up".into(),
        ReplacementKind::AsTurnedFaceUpAttach { .. } => "Attached as it is turned face up".into(),
        ReplacementKind::RadiationGain => "Life is gained from radiation".into(),
        ReplacementKind::SkipPart { .. } => "The step or phase is skipped".into(),
        ReplacementKind::CoinFlip { .. } => "The coin flip changes".into(),
        ReplacementKind::DieRoll { .. } => "The die roll changes".into(),
    }
}

/// Where an effect comes in the order of rule 616.1 for a permanent that enters: effects that
/// replace themselves, then those that change who controls it, then those that make it a copy,
/// then all others.
fn enter_tier(rec: &ReplacementEffectRecord) -> u8 {
    if rec.effect.is_self && !matches!(rec.effect.kind, ReplacementKind::EntersAsCopy { .. }) {
        return 0;
    }
    match rec.effect.kind {
        ReplacementKind::EntersUnderControl { .. } => 1,
        ReplacementKind::EntersAsCopy { .. } => 2,
        _ => 3,
    }
}

/// Applies a single chosen replacement effect to mutate the pending event (Rule 614.5).
pub fn apply_replacement_to_event(game: &mut Game, rec_id: u64, event: &mut PendingEvent) {
    let active = collect_active_replacement_effects(game, None);
    let Some(rec) = active.into_iter().find(|r| r.id == rec_id) else {
        return;
    };

    // A life gain that is replaced by drawing becomes a draw, which other effects may then
    // replace in turn (rule 616.2).
    if let (
        ReplacementKind::LifeGain {
            modification: LifeGainModification::DrawThatMany,
            ..
        },
        PendingEvent::LifeGain { player, amount },
    ) = (&rec.effect.kind, &*event)
    {
        let draw = PendingEvent::Draw {
            player: *player,
            count: amount.to_usize().unwrap_or(0),
            step: None,
            action: None,
        };
        *event = draw;
        return;
    }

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
            *as_enters_choice = Some(choice.clone());
        }
        (
            ReplacementKind::EntersUnderControl { .. },
            PendingEvent::EntersBattlefield { controller, .. },
        ) => {
            *controller = rec.controller;
        }
        // What an entering permanent copies is chosen by its controller, not applied here
        // (see `apply_enters_battlefield_replacements`).
        (ReplacementKind::EntersAsCopy { .. }, PendingEvent::EntersBattlefield { .. }) => {}
        (
            ReplacementKind::ZoneChange {
                replacement_to,
                delayed,
                ..
            },
            PendingEvent::ZoneChange { object, to, .. },
        ) => {
            if let Some(ability) = delayed {
                let id = game.gen_group_id().0;
                let snapshot = game
                    .snapshot_object(*object, ZoneId::Battlefield)
                    .map(Box::new);
                game.delayed_triggers.push(crate::triggers::DelayedTrigger {
                    id,
                    source: rec.source,
                    controller: rec.controller,
                    ability: (**ability).clone(),
                    one_shot: true,
                    until_end_of_turn: true,
                    object: snapshot,
                    x_value: None,
                    granter: None,
                });
            }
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
            // The cards a replacement effect of a permanent exiles are linked to that
            // permanent (rules 607.2b and 614.14).
            if *replacement_to == ZoneKind::Exile && game.battlefield.find(rec.source).is_some() {
                let grant = replacement_granter(game, &rec);
                let copy = replacement_copy_link(game, &rec);
                let source = game
                    .pin(ZoneId::Battlefield, rec.source)
                    .unwrap_or(rec.source);
                let link = crate::object::ExileLink {
                    source,
                    grant,
                    copy,
                };
                game.replacement_exiles.push((*object, link));
            }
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
                action: ev_action,
                count,
                ..
            },
        ) => {
            // A draw of several cards changes as a whole, before the single draws (rule 121.2a).
            if *action == DrawReplacementAction::OneMoreCard {
                *count += 1;
            } else {
                *ev_action = Some(*action);
            }
        }
        (
            ReplacementKind::Damage { modification, .. },
            PendingEvent::Damage {
                amount,
                source,
                target,
                ..
            },
        ) => {
            let before = amount.clone();
            let (hit_source, hit_target) = (*source, *target);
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
                DamageModification::RedirectToSource => {
                    // The effect does nothing when its source can no longer take the damage
                    // (rule 614.9).
                    let can_take = game.battlefield.find(rec.source).is_some_and(|g| {
                        let chars = game.compute_characteristics(g);
                        [CardType::Creature, CardType::Planeswalker, CardType::Battle]
                            .iter()
                            .any(|t| chars.card_types.contains(t))
                    });
                    if can_take {
                        *target = TargetChoice::Object(rec.source);
                    }
                }
                DamageModification::PreventAll | DamageModification::PreventAllThenGainLife => {
                    // A shield for the next time a source deals damage is then used up.
                    let single = game
                        .shield_sources
                        .iter()
                        .any(|(id, s)| *id == rec_id && s.single_use);
                    if single && *amount > Qty::ZERO {
                        if let Some(r) =
                            game.replacement_effects.iter_mut().find(|r| r.id == rec_id)
                        {
                            r.remaining_shield = Some(Qty::ZERO);
                        }
                    }
                    *amount = Qty::ZERO;
                }
                DamageModification::Reduce(val) => {
                    let cut = match val {
                        Value::Fixed(q) => q.clone(),
                        _ => Qty::from(game.eval_board_value(val, rec.controller, rec.source)),
                    };
                    *amount = if *amount > cut {
                        amount.clone() - cut
                    } else {
                        Qty::ZERO
                    };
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
            // Damage that a prevention effect stops is an event of its own (rule 615.13).
            let prevents = matches!(
                modification,
                DamageModification::PreventAll
                    | DamageModification::PreventAllThenGainLife
                    | DamageModification::PreventNext(_)
                    | DamageModification::Reduce(_)
            );
            if prevents && *amount < before {
                game.game_events.push(GameEvent {
                    kind: GameEventKind::DamagePrevented {
                        source: hit_source,
                        target: hit_target,
                        amount: before.clone() - amount.clone(),
                    },
                    qty: Qty::ONE,
                });
                // The additional effect takes place right after the prevention (rule 615.5).
                if matches!(modification, DamageModification::PreventAllThenGainLife) {
                    game.apply_and_execute_event(PendingEvent::LifeGain {
                        player: rec.controller,
                        amount: before.clone() - amount.clone(),
                    });
                }
            }
        }
        (
            ReplacementKind::TokenCreation { multiplier, .. },
            PendingEvent::CreateTokens { qty, .. },
        ) => {
            *qty = qty.clone() * Qty::from(*multiplier as i64);
        }
        (
            ReplacementKind::Counters { modification, .. },
            PendingEvent::PutCounters { count, .. },
        ) => {
            *count = change_counter_count(count, *modification);
        }
        (
            ReplacementKind::Counters { modification, .. },
            PendingEvent::EntersBattlefield { counters, .. },
        ) => {
            for (_, n) in counters.iter_mut() {
                *n = change_counter_count(n, *modification);
            }
        }
        (
            ReplacementKind::ManaProduction { multiplier, .. },
            PendingEvent::ManaProduced { mana, snow, .. },
        ) => {
            // Any limit on the mana applies to all of it (rule 106.6a).
            let times = Qty::from(i64::from(*multiplier));
            for m in mana.iter_mut() {
                m.qty = m.qty.clone() * times.clone();
            }
            *snow = snow.clone() * times;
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
                // Turned into a draw before this match.
                LifeGainModification::DrawThatMany => {}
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
                let applied = applied_ids.iter().filter(|id| **id == r.id).count();
                applied < replacement_copies(game, r)
                    && replacement_applies_to_event(game, r, &event)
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

/// Applies every replacement and prevention effect that applies to an event, in the order they
/// were made, when the event cannot wait for a player to order them (combat damage, rule 616.1).
pub fn apply_replacement_chain_in_order(game: &mut Game, event: PendingEvent) -> PendingEvent {
    let mut applied_ids = Vec::new();
    let mut event = event;
    loop {
        match apply_replacement_chain(game, event, applied_ids) {
            Ok(done) => return done,
            Err(choice) => {
                let first = choice.candidate_ids[0];
                event = choice.event;
                applied_ids = choice.applied_ids;
                applied_ids.push(first);
                apply_replacement_to_event(game, first, &mut event);
            }
        }
    }
}

impl Game {
    /// The permanent on the table that generates a replacement or prevention effect, if any
    /// (rule 616.1): the player picks it there.
    fn replacement_source_tile(&self, source: GroupId) -> Option<GroupId> {
        self.battlefield.find(source).map(|g| g.id)
    }

    /// Asks the affected player which of several replacement or prevention effects applies
    /// first (rule 616.1). A second event waits until the first one is settled.
    fn ask_replacement_choice(&mut self, choice: PendingReplacementChoice) {
        if self.pending_replacement.is_some() {
            self.queued_replacements.push(choice);
            return;
        }
        let active = collect_active_replacement_effects(self, None);
        let options = choice
            .candidate_ids
            .iter()
            .map(|&cid| {
                let rec = active.iter().find(|r| r.id == cid);
                crate::decision::ReplacementOption {
                    effect_id: cid,
                    description: rec
                        .map(|r| describe_replacement(&r.effect.kind))
                        .unwrap_or_default(),
                    source_name: rec.map(|r| r.source_name.clone()).unwrap_or_default(),
                    source: rec.and_then(|r| self.replacement_source_tile(r.source)),
                }
            })
            .collect();
        let seat = choice.seat;
        let event = choice.event.to_game_event();
        self.pending_replacement = Some(choice);
        self.pending_request = Some(DecisionRequest::ChooseReplacement {
            seat,
            event,
            options,
        });
    }

    /// Applies replacement effects (Rule 616.1) to an event and executes the final result.
    pub fn apply_and_execute_event(&mut self, event: PendingEvent) {
        // An event that can't happen is not replaced either (rule 614.17c).
        if let PendingEvent::LifeGain { player, .. } = &event
            && self.player_cant_gain_life(*player)
        {
            return;
        }
        // A card in a graveyard that can't enter the battlefield stays where it is (rule 614.17d).
        if let PendingEvent::ZoneChange {
            object,
            from: ZoneId::Graveyard(owner),
            to: ZoneId::Battlefield,
            ..
        } = &event
            && self.card_cant_enter_from_graveyard(*object, *owner)
        {
            return;
        }
        match apply_replacement_chain(self, event, Vec::new()) {
            Ok(final_ev) => {
                self.execute_final_event(final_ev);
            }
            Err(pending_choice) => self.ask_replacement_choice(*pending_choice),
        }
    }

    /// Whether a "can't" effect stops this player from paying life (rule 614.17).
    pub(crate) fn event_is_prohibited(
        &self,
        event: mtg_ir::replacement::ProhibitedEvent,
        seat: usize,
    ) -> bool {
        collect_active_replacement_effects(self, None)
            .iter()
            .any(|r| match &r.effect.kind {
                ReplacementKind::CantHappen { player, event: e } => {
                    *e == event && player_matches(r.controller, player, seat)
                }
                _ => false,
            })
    }

    /// Whether a "can't enter the battlefield" effect covers this card of a graveyard.
    fn card_cant_enter_from_graveyard(&self, object: GroupId, owner: usize) -> bool {
        let Some(group) = self.players[owner].graveyard.find(object) else {
            return false;
        };
        let Some(def) = self.get_card_def(&group.state.kind) else {
            return false;
        };
        let types = def.active_face(&group.state).card_types.clone();
        collect_active_replacement_effects(self, None)
            .iter()
            .any(|r| match &r.effect.kind {
                ReplacementKind::CantHappen {
                    event:
                        mtg_ir::replacement::ProhibitedEvent::CardEntersFromGraveyard { card_type },
                    ..
                } => types.contains(card_type),
                _ => false,
            })
    }

    /// Executes an event after all applicable replacement effects have been applied.
    pub fn execute_final_event(&mut self, mut event: PendingEvent) {
        // A permanent with a finality counter is exiled instead of going to a graveyard
        // (rule 122.1h).
        if let PendingEvent::ZoneChange {
            object,
            from: ZoneId::Battlefield,
            to: to @ ZoneId::Graveyard(_),
            ..
        } = &mut event
            && self.battlefield.find(*object).is_some_and(|g| {
                g.state
                    .counters
                    .get(&CounterKind::Finality)
                    .is_some_and(|q| q.is_positive())
            })
        {
            *to = ZoneId::Exile;
        }
        // A commander that would go to a hand or library may go to the command zone instead
        // (rule 903.9b), which its owner chooses first.
        let event = self.astrotorium_redirect(event);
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
                chosen,
                ..
            } => {
                // A pile of identical tokens that enter together all get the same changes.
                let pile = self
                    .battlefield
                    .find(object)
                    .map(|g| g.qty.clone())
                    .unwrap_or(Qty::ONE);
                // A replacement effect may change under whose control it enters (rule 616.1b).
                if self
                    .battlefield
                    .find(object)
                    .is_some_and(|g| g.state.controller.0 != controller)
                {
                    self.modify_battlefield_state(object, &pile, |state| {
                        state.controller.0 = controller;
                    });
                    self.bump_characteristics_generation();
                }
                if tapped {
                    self.modify_battlefield_state(object, &pile, |state| {
                        state.tapped = true;
                    });
                }
                if let Some(value) = chosen {
                    self.modify_battlefield_state(object, &Qty::ONE, |state| {
                        state.chosen = Some(value);
                    });
                }
                self.note_entering_aura(object);
                self.sync_static_copy_effects();
                for (counter_kind, count) in counters {
                    if self.permanent_blocks_counters(object, counter_kind) {
                        continue;
                    }
                    let count =
                        &count * &Qty::from(self.counters_put_factor(controller, counter_kind));
                    self.modify_battlefield_state(object, &pile, |state| {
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
                        qty: pile.clone(),
                    });
                }
            }
            PendingEvent::ZoneChange {
                object,
                from,
                to,
                qty,
            } => {
                // The objects that move. Permanents that leave a pile behind get an id of their
                // own, so that an ability about them does not mean the rest of the pile.
                let mut mover = object;
                let moved_group = match from {
                    ZoneId::Battlefield => {
                        let new_split_id = self.gen_group_id();
                        let g = self.battlefield.split_off(object, &qty, new_split_id);
                        if let Some(split) = &g {
                            mover = split.id;
                            self.lki.record_split(object, mover);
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
                    if to != ZoneId::Battlefield {
                        self.reveal_if_face_down(&group.state);
                    }
                    // What moves is a new object with no memory of its old zone (rule 400.7),
                    // except a permanent spell that becomes a permanent as it resolves.
                    // A melded permanent that leaves is two cards: the second one is put into
                    // the same zone (rule 713.8).
                    let melded_partner = (from == ZoneId::Battlefield && to != ZoneId::Battlefield)
                        .then(|| group.state.melded.clone())
                        .flatten();
                    let merged_top_is_token =
                        matches!(group.state.kind, crate::object::ObjectKind::Token(_));
                    let merged_components =
                        if from == ZoneId::Battlefield && to != ZoneId::Battlefield {
                            group.state.merged.clone()
                        } else {
                            Vec::new()
                        };
                    let meld_owner = group.state.owner.0;
                    let enters_melded = from == ZoneId::Exile
                        && to == ZoneId::Battlefield
                        && group.state.melded.is_some();
                    let permanent_spell_resolves =
                        from == ZoneId::Stack && to == ZoneId::Battlefield;
                    // The cards a stickered melded or merged permanent becomes (rule 123.5c).
                    let keeper = (from == ZoneId::Battlefield
                        && matches!(to, ZoneId::Graveyard(_) | ZoneId::Exile | ZoneId::Command)
                        && !group.state.stickers.is_empty()
                        && (melded_partner.is_some() || !merged_components.is_empty()))
                    .then(|| crate::stickers::StickerKeeper {
                        owner: meld_owner,
                        zone: to,
                        cards: std::iter::once(&group.state.kind)
                            .chain(merged_components.iter().map(|part| &part.kind))
                            .filter_map(|kind| match kind {
                                crate::object::ObjectKind::Card(id) => Some(id.clone()),
                                _ => None,
                            })
                            .chain(melded_partner.iter().map(|info| info.other.clone()))
                            .collect(),
                        stickers: std::mem::take(&mut group.state.stickers),
                        asking: false,
                    });
                    if !permanent_spell_resolves && !enters_melded {
                        group.state.become_new_object();
                        // Stickers are lost in a hidden zone (rule 123.5).
                        if matches!(to, ZoneId::Hand(_) | ZoneId::Library(_)) {
                            group.state.stickers.clear();
                        }
                    }
                    let mut landed: Option<GroupId> = None;
                    let mut saga_entered: Option<GroupId> = None;
                    match to {
                        ZoneId::Exile => {
                            // The cards of a merged permanent get timestamps (rule 731.3b).
                            if !merged_components.is_empty() {
                                group.state.timestamp = crate::object::Stamp(self.gen_timestamp());
                            }
                            let exile_gid = self.gen_group_id();
                            group.state.held_by = self.exile_hold;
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
                            self.note_graveyard_entry(owner, &group.state, &group.qty);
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
                            // An effect may say under whose control the card enters.
                            if let Some(seat) = self.entering_controller.take() {
                                group.state.controller = crate::object::PlayerId(seat);
                            }
                            if let Some(c) = self.entering_controller.take() {
                                group.state.controller = crate::object::PlayerId(c);
                            }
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
                        self.lki.record_move(mover, to, group);
                        if to == ZoneId::Exile {
                            self.link_replaced_exile(object, &qty, group);
                        }
                    }
                    if let Some(info) = melded_partner {
                        self.place_meld_partner(&info, meld_owner, to);
                    }
                    if !merged_components.is_empty() {
                        self.place_merged(
                            &merged_components,
                            meld_owner,
                            to,
                            merged_top_is_token,
                            landed,
                        );
                    }
                    if let Some(keeper) = keeper {
                        self.hold_stickers(keeper);
                    }
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::ZoneChange {
                            object: mover,
                            from,
                            to,
                        },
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
                Some(DrawReplacementAction::OneMoreCard) => self.raw_draw_cards(player, count + 1),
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
                        && self.consume_shield_counter(gid, &qty)
                    {
                        return;
                    }
                    match target {
                        TargetChoice::Player(p) => {
                            // A player who can't lose life is still dealt the damage (rule 119.8).
                            if !self.player_cant_lose_life(p.0) {
                                self.players[p.0].life -= &amount;
                                self.push_life_lost(p.0, &amount);
                            }
                            if is_combat {
                                self.record_commander_damage(source, p.0, &amount);
                            }
                            self.game_events.push(GameEvent {
                                kind: GameEventKind::Damage {
                                    source,
                                    target,
                                    amount: amount.clone(),
                                    excess: Qty::ZERO,
                                },
                                qty: Qty::ONE,
                            });
                            self.gain_life_from_lifelink(source, amount);
                        }
                        TargetChoice::Object(gid) => {
                            let dmg = amount.to_i64().unwrap_or(0) as i32;
                            let deathtouch = self.source_has_deathtouch(source);
                            let excess = self.excess_over_lethal(&target, &amount, deathtouch);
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
                                    state.deathtouch_damage |= deathtouch;
                                })
                            };

                            if let Some(damaged) = modified {
                                let all = &amount * &qty;
                                self.game_events.push(GameEvent {
                                    kind: GameEventKind::Damage {
                                        source,
                                        target: TargetChoice::Object(damaged),
                                        amount,
                                        excess,
                                    },
                                    qty,
                                });
                                self.gain_life_from_lifelink(source, all);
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
                let mut state = ObjectState::new_token(definition.clone(), PlayerId(seat));
                // A Saga token enters with a lore counter like a Saga card (rule 715.3a).
                let is_saga = definition
                    .subtypes
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case("Saga"));
                if is_saga {
                    state.counters.insert(CounterKind::Lore, Qty::ONE);
                }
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
                if is_saga {
                    self.push_first_saga_chapter(actual_gid);
                }
            }
            // Counters that can't be put on the permanent are not put on it (rule 113.6i).
            PendingEvent::PutCounters {
                object, counter, ..
            } if self.permanent_blocks_counters(object, counter) => {}
            PendingEvent::PutCounters {
                object,
                counter,
                count,
                qty,
                ..
            } => {
                let old_lore = self
                    .battlefield
                    .find(object)
                    .and_then(|g| g.state.counters.get(&CounterKind::Lore))
                    .and_then(|q| q.to_i64())
                    .unwrap_or(0);
                if let Some(changed) = self.modify_battlefield_state(object, &qty, |state| {
                    *state.counters.entry(counter).or_insert(Qty::ZERO) += &count;
                }) {
                    // A chapter ability triggers for every chapter number the lore counters
                    // passed (rule 715.2b).
                    if counter == CounterKind::Lore {
                        let put = count.to_i64().unwrap_or(0);
                        for chapter in (old_lore + 1)..=(old_lore + put) {
                            self.game_events.push(GameEvent {
                                kind: GameEventKind::SagaChapter {
                                    saga: changed,
                                    chapter: Some(chapter as u32),
                                },
                                qty: Qty::ONE,
                            });
                        }
                    }
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::Counters {
                            object,
                            counter,
                            count,
                        },
                        qty,
                    });
                }
            }
            PendingEvent::ManaProduced {
                seat,
                source,
                tapped,
                mana,
                snow,
            } => {
                let pool = &mut self.players[seat].mana_pool;
                for m in &mana {
                    pool.add_limited(m.color, &m.qty, m.restriction.as_ref());
                }
                pool.snow += &snow;
                if tapped.is_positive() && !mana.is_empty() {
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::TappedForMana {
                            object: source,
                            player: seat,
                        },
                        qty: tapped,
                    });
                }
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
            Value::CreaturesAttackedThisTurn => {
                let controller = self
                    .battlefield
                    .find(object)
                    .map_or(0, |g| g.state.controller.0);
                self.creatures_attacked_this_turn(controller)
            }
            Value::CommanderProperty { player, prop } => {
                let controller = self
                    .battlefield
                    .find(object)
                    .map_or(0, |g| g.state.controller.0);
                self.commander_property(player, controller, prop.clone())
            }
            Value::CommanderColorIdentityCount(player) => {
                let controller = self
                    .battlefield
                    .find(object)
                    .map_or(0, |g| g.state.controller.0);
                self.commander_color_identity_count(player, controller)
                    .unwrap_or(Qty::ZERO)
            }
            Value::CardsDrawnThisTurn(player) => {
                let controller = self
                    .battlefield
                    .find(object)
                    .map_or(0, |g| g.state.controller.0);
                self.most_cards_drawn_this_turn(player, controller)
            }
            Value::PlayerStat { stat, player } => {
                let controller = self
                    .battlefield
                    .find(object)
                    .map_or(0, |g| g.state.controller.0);
                self.eval_player_stat(stat, player, controller)
            }
            Value::CardsInHand => {
                let controller = self
                    .battlefield
                    .find(object)
                    .map_or(0, |g| g.state.controller.0);
                self.players[controller].hand.total_count()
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
            Value::ColorPairs(filter) => {
                let controller = self
                    .battlefield
                    .find(object)
                    .map_or(0, |g| g.state.controller.0);
                self.count_color_pairs(filter, controller, object)
            }
            Value::ExcessDamage | Value::StickerStat(_) | Value::LinkedExiled(_) => Qty::ZERO,
            Value::ChosenAmount => Qty::ZERO,
            Value::EventAmount
            | Value::Property { .. }
            | Value::Count(_)
            | Value::DieResult
            | Value::StoredDieSum => Qty::ONE,
        }
    }

    /// Evaluates entering-the-battlefield replacement effects (enters tapped, enters with counters, etc.)
    pub fn apply_enters_battlefield_replacements(&mut self, gid: GroupId, controller: usize) {
        // Permanents that enter together are asked one after the other (rule 614.12b), and
        // only once all of them have left their old zones (rule 614.13a).
        if self.enter_hold || self.pending_enter_copy.is_some() {
            self.enter_queue.push((gid, controller));
            return;
        }
        let mut ev = PendingEvent::EntersBattlefield {
            object: gid,
            controller,
            tapped: false,
            counters: Vec::new(),
            as_enters_choice: None,
            chosen: None,
        };

        let mut active = collect_active_replacement_effects(self, None);
        // Rule 616.1a-c: effects that replace themselves, then those that change who controls
        // the permanent, then those that make it a copy, apply before the others.
        active.sort_by_key(enter_tier);

        let mut copy_choice = None;
        for r in active {
            if enter_tier(&r) == 3 || !replacement_applies_to_event(self, &r, &ev) {
                continue;
            }
            if let ReplacementKind::EntersAsCopy { filter, exceptions } = &r.effect.kind {
                copy_choice = Some((filter.clone(), exceptions.clone()));
                continue;
            }
            apply_replacement_to_event(self, r.id, &mut ev);
        }

        // "You may have this enter as a copy of a permanent": its controller chooses which
        // one, or declines (rule 614.12). The copy comes before the other effects, which then
        // see what it copies (rule 616.1c).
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
                    optional: true,
                    source_name: asker.source_name,
                    text: asker.text,
                });
                self.pending_enter_copy = Some(PendingEnterCopy {
                    event: ev,
                    exceptions,
                    candidates,
                    choice_options: Vec::new(),
                    held_counters: Vec::new(),
                    held_linked: Vec::new(),
                });
                return;
            }
        }
        self.continue_enters(ev);
    }

    /// Applies the replacement effects of the next permanent that entered together with one
    /// that has been answered, until one asks a question or none are left (rule 614.12b).
    pub(crate) fn resume_entering(&mut self) {
        while self.pending_enter_copy.is_none() && !self.enter_hold && !self.enter_queue.is_empty()
        {
            let (gid, controller) = self.enter_queue.remove(0);
            if self.battlefield.find(gid).is_some() {
                self.apply_enters_battlefield_replacements(gid, controller);
            }
        }
    }

    /// What follows the answer to a question that an entering permanent asked: the other
    /// permanents that entered with it, then the effect that moved them.
    pub(crate) fn after_enter_answer(&mut self) {
        if self.pending_request.is_none() {
            self.resume_entering();
        }
        if self.pending_request.is_none() && self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
    }

    /// Answers "exile any number of cards from your graveyard" as a permanent enters. A card
    /// is named once for each of the pile that goes (rule 614.13a).
    pub(crate) fn apply_choose_graveyard_cards(
        &mut self,
        choices: Vec<GroupId>,
    ) -> Result<(), crate::decision::DecisionError> {
        let Some(pending) = self.pending_enter_copy.as_ref() else {
            return Err(crate::decision::DecisionError::InvalidDecision(
                "No choice of cards is pending".into(),
            ));
        };
        let PendingEvent::EntersBattlefield { controller, .. } = pending.event else {
            return Err(crate::decision::DecisionError::InvalidDecision(
                "No choice of cards is pending".into(),
            ));
        };
        let candidates = pending.candidates.clone();
        let mut wanted: Vec<(GroupId, usize)> = Vec::new();
        for id in &choices {
            if !candidates.contains(id) {
                return Err(crate::decision::DecisionError::InvalidDecision(
                    "That card cannot be chosen".into(),
                ));
            }
            match wanted.iter_mut().find(|(g, _)| g == id) {
                Some((_, n)) => *n += 1,
                None => wanted.push((*id, 1)),
            }
        }
        for (id, n) in &wanted {
            let have = self.players[controller]
                .graveyard
                .find(*id)
                .and_then(|g| g.qty.to_usize())
                .unwrap_or(0);
            if *n > have {
                return Err(crate::decision::DecisionError::InvalidDecision(
                    "The graveyard has fewer of that card".into(),
                ));
            }
        }
        let pending = self.pending_enter_copy.take().ok_or_else(|| {
            crate::decision::DecisionError::InvalidDecision("No choice is pending".into())
        })?;
        self.pending_request = None;
        // The cards are linked to the permanent that is entering (rule 607.2b).
        let entering = match &pending.event {
            PendingEvent::EntersBattlefield { object, .. } => Some(*object),
            _ => None,
        };
        for (id, n) in wanted {
            if let Some(source) = entering {
                let link = crate::object::ExileLink {
                    source,
                    grant: None,
                    copy: None,
                };
                self.replacement_exiles.push((id, link));
            }
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                object: id,
                from: ZoneId::Graveyard(controller),
                to: ZoneId::Exile,
                qty: Qty::from(n),
            });
        }
        self.execute_final_event(pending.event);
        self.after_enter_answer();
        self.decision_log
            .push(crate::decision::Decision::ChooseGraveyardCards { choices });
        self.priority_player = Some(self.active_player);
        self.consecutive_passes = 0;
        Ok(())
    }

    /// Applies the effects that come after a copy (rule 616.1e), asks what the permanent
    /// asks as it enters, and lets it enter.
    fn continue_enters(&mut self, mut ev: PendingEvent) {
        let PendingEvent::EntersBattlefield {
            object: gid,
            controller,
            ..
        } = ev
        else {
            return;
        };
        let mut active = collect_active_replacement_effects(self, None);
        active.sort_by_key(enter_tier);
        for r in active {
            if enter_tier(&r) != 3 {
                continue;
            }
            // Each permanent of a pile has an effect of its own (rule 614.5).
            for _ in 0..replacement_copies(self, &r) {
                if !replacement_applies_to_event(self, &r, &ev) {
                    break;
                }
                apply_replacement_to_event(self, r.id, &mut ev);
            }
        }

        // "As this enters, pay any amount of life": its controller names the amount (rule 607.2g).
        if matches!(
            &ev,
            PendingEvent::EntersBattlefield {
                as_enters_choice: Some(AsEntersChoice::PayAnyLife),
                ..
            }
        ) {
            let life = self.players[controller].life.to_i64().unwrap_or(0).max(0);
            let asker = self
                .battlefield
                .find(gid)
                .map(|g| self.enters_choose_asker(&g.state))
                .unwrap_or_default();
            self.pending_request = Some(DecisionRequest::ChooseX {
                seat: controller,
                spell_group_id: gid,
                min: Qty::ZERO,
                max: Some(Qty::from(life)),
                cancellable: false,
                source_name: asker.source_name,
                text: asker.text,
                pays_life: true,
            });
            self.pending_enter_copy = Some(PendingEnterCopy {
                event: ev,
                exceptions: Vec::new(),
                candidates: Vec::new(),
                choice_options: Vec::new(),
                held_counters: Vec::new(),
                held_linked: Vec::new(),
            });
            return;
        }

        // "As this enters, exile any number of cards from your graveyard": its controller picks
        // them. A card that enters at the same time cannot be picked (rule 614.13a), and those
        // already left the graveyard.
        if let PendingEvent::EntersBattlefield {
            as_enters_choice: Some(AsEntersChoice::ExileFromGraveyard { filter }),
            ..
        } = &ev
        {
            let options: Vec<GroupId> = self.players[controller]
                .graveyard
                .runs
                .iter()
                .filter(|g| {
                    matches!(g.state.kind, crate::ObjectKind::Card(_))
                        && self.state_matches_filter(&g.state, filter, controller)
                })
                .map(|g| g.id)
                .collect();
            if !options.is_empty() {
                let asker = self
                    .battlefield
                    .find(gid)
                    .map(|g| self.enters_choose_asker(&g.state))
                    .unwrap_or_default();
                self.pending_request = Some(DecisionRequest::ChooseGraveyardCards {
                    seat: controller,
                    object: gid,
                    options: options.clone(),
                    max: None,
                    cost: false,
                    cancellable: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
                self.pending_enter_copy = Some(PendingEnterCopy {
                    event: ev,
                    exceptions: Vec::new(),
                    candidates: options,
                    choice_options: Vec::new(),
                    held_counters: Vec::new(),
                    held_linked: Vec::new(),
                });
                return;
            }
        }

        // "As this enters, choose a <permanent>" (rule 707.2c): its controller picks one now.
        if let PendingEvent::EntersBattlefield {
            as_enters_choice: Some(AsEntersChoice::Permanent { filter }),
            chosen: None,
            ..
        } = &ev
        {
            let candidates = self.enter_copy_candidates(gid, controller, Some(filter));
            if let [only] = candidates[..] {
                self.record_enter_choice(&mut ev, mtg_ir::ChosenValue::Object { id: only.0 });
                self.execute_final_event(ev);
                return;
            }
            if !candidates.is_empty() {
                let asker = self
                    .battlefield
                    .find(gid)
                    .map(|g| self.enters_choose_asker(&g.state))
                    .unwrap_or_default();
                self.pending_request = Some(DecisionRequest::ChooseCopy {
                    seat: controller,
                    object: gid,
                    candidates: candidates.clone(),
                    optional: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
                self.pending_enter_copy = Some(PendingEnterCopy {
                    event: ev,
                    exceptions: Vec::new(),
                    candidates,
                    choice_options: Vec::new(),
                    held_counters: Vec::new(),
                    held_linked: Vec::new(),
                });
                return;
            }
        }

        // "As this enters, choose ...": its controller chooses before it enters, and its
        // other abilities refer to the choice (rule 607.2d).
        if let PendingEvent::EntersBattlefield {
            as_enters_choice: Some(choice),
            ..
        } = &ev
        {
            let is_turn_up_only = matches!(
                choice,
                AsEntersChoice::CharacteristicOptions {
                    as_turned_face_up: true,
                    ..
                }
            );
            if !is_turn_up_only {
                let options = self.as_enters_choice_options(choice, controller);
                // A cost that cannot be paid is not paid, and nobody is asked.
                if matches!(choice, AsEntersChoice::MayPayLife { .. }) && options.len() == 1 {
                    let value = options[0].clone();
                    self.record_enter_choice(&mut ev, value);
                    self.execute_final_event(ev);
                    return;
                }
                let choice_kind = match choice {
                    AsEntersChoice::CardName { filter } => {
                        Some(mtg_ir::NamedChoiceKind::CardName {
                            filter: filter.clone(),
                        })
                    }
                    AsEntersChoice::CreatureType => Some(mtg_ir::NamedChoiceKind::CreatureType),
                    _ => None,
                };
                if !options.is_empty() || choice_kind.is_some() {
                    let asker = self
                        .battlefield
                        .find(gid)
                        .map(|g| self.enters_choose_asker(&g.state))
                        .unwrap_or_default();
                    self.pending_request = Some(DecisionRequest::ChooseNamed {
                        seat: controller,
                        object: gid,
                        options: options.clone(),
                        words: match choice {
                            AsEntersChoice::Words { words } => words.clone(),
                            _ => Vec::new(),
                        },
                        choice_kind,
                        source_name: asker.source_name,
                        text: asker.text,
                    });
                    self.pending_enter_copy = Some(PendingEnterCopy {
                        event: ev,
                        exceptions: Vec::new(),
                        candidates: Vec::new(),
                        choice_options: options,
                        held_counters: Vec::new(),
                        held_linked: Vec::new(),
                    });
                    return;
                }
            }
        }

        // A battle's protector is chosen as it enters (rules 310.9a and 310.12a).
        let Some(ev) = self.ask_entering_protector(ev, gid, controller) else {
            return;
        };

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
                Some(f) => self.matches_filter_static(g, f, controller),
                None => true,
            })
            .map(|g| g.id)
            .collect()
    }

    /// Makes an entering permanent a copy (rule 614.12).
    fn install_enter_copy(
        &mut self,
        object: GroupId,
        controller: usize,
        copiable: mtg_ir::CopiableValues,
        exceptions: Vec<mtg_ir::ContinuousModification>,
        art: Option<crate::copy::ArtSource>,
    ) {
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

    /// Finishes an entering permanent once its controller has said what it copies.
    pub(crate) fn finish_enter_copy(
        &mut self,
        choice: Option<GroupId>,
    ) -> Result<(), crate::decision::DecisionError> {
        let pending = self.pending_enter_copy.take().ok_or_else(|| {
            crate::decision::DecisionError::InvalidDecision("No copy choice is pending".into())
        })?;
        let mut ev = pending.event;
        if matches!(
            &ev,
            PendingEvent::EntersBattlefield {
                as_enters_choice: Some(AsEntersChoice::Permanent { .. }),
                ..
            }
        ) {
            let Some(chosen) = choice else {
                self.pending_enter_copy = Some(PendingEnterCopy {
                    event: ev,
                    ..pending
                });
                return Err(crate::decision::DecisionError::InvalidDecision(
                    "You must choose a permanent".into(),
                ));
            };
            if !pending.candidates.contains(&chosen) {
                self.pending_enter_copy = Some(PendingEnterCopy {
                    event: ev,
                    ..pending
                });
                return Err(crate::decision::DecisionError::InvalidDecision(
                    "That permanent cannot be chosen".into(),
                ));
            }
            self.pending_request = None;
            self.record_enter_choice(&mut ev, mtg_ir::ChosenValue::Object { id: chosen.0 });
            self.continue_enters(ev);
            self.after_enter_answer();
            self.priority_player = Some(self.active_player);
            self.consecutive_passes = 0;
            return Ok(());
        }
        let mut held = pending.held_counters;
        let mut held_linked = pending.held_linked;
        // The counters of this copy effect's exception are put on it unless another copy
        // effect follows (rule 707.9e).
        let (linked, rest): (Vec<_>, Vec<_>) = pending
            .exceptions
            .into_iter()
            .partition(|e| matches!(e, mtg_ir::ContinuousModification::LinkedTrigger { .. }));
        let (own_counters, exceptions): (Vec<_>, Vec<_>) = rest
            .into_iter()
            .partition(|e| matches!(e, mtg_ir::ContinuousModification::EntersWithCounters { .. }));
        let own_counters: Vec<_> = own_counters
            .into_iter()
            .filter_map(|e| match e {
                mtg_ir::ContinuousModification::EntersWithCounters { counter, count } => {
                    Some((counter, count))
                }
                _ => None,
            })
            .collect();
        if let Some(chosen) = choice {
            if !pending.candidates.contains(&chosen) {
                let mut restored = exceptions;
                restored.extend(linked);
                restored.extend(own_counters.into_iter().map(|(counter, count)| {
                    mtg_ir::ContinuousModification::EntersWithCounters { counter, count }
                }));
                self.pending_enter_copy = Some(PendingEnterCopy {
                    event: ev,
                    exceptions: restored,
                    candidates: pending.candidates,
                    choice_options: pending.choice_options,
                    held_counters: held,
                    held_linked,
                });
                return Err(crate::decision::DecisionError::InvalidDecision(
                    "That permanent cannot be copied".into(),
                ));
            }
            // Another copy effect follows the earlier one, so its counters are lost.
            held.clear();
            held_linked.clear();
            let art = self.art_source_of_object(chosen);
            if let Some(copiable) = self.copiable_values_of(chosen) {
                // A copied permanent that itself enters as a copy asks again (rule 707.9e).
                let again = copiable.abilities.iter().find_map(|a| match a {
                    mtg_ir::Ability::Static(sa) => match sa.replacement.as_ref().map(|r| &r.kind) {
                        Some(ReplacementKind::EntersAsCopy { filter, exceptions }) => {
                            Some((filter.clone(), exceptions.clone()))
                        }
                        _ => None,
                    },
                    _ => None,
                });
                if let PendingEvent::EntersBattlefield {
                    object, controller, ..
                } = &ev
                {
                    let (object, controller) = (*object, *controller);
                    self.install_enter_copy(object, controller, copiable, exceptions, art);
                    if let Some((filter, next_exceptions)) = again {
                        let candidates =
                            self.enter_copy_candidates(object, controller, filter.as_ref());
                        if !candidates.is_empty() {
                            let asker = self
                                .battlefield
                                .find(object)
                                .map(|g| self.enters_as_copy_asker(&g.state))
                                .unwrap_or_default();
                            self.pending_request = Some(DecisionRequest::ChooseCopy {
                                seat: controller,
                                object,
                                candidates: candidates.clone(),
                                optional: true,
                                source_name: asker.source_name,
                                text: asker.text,
                            });
                            self.pending_enter_copy = Some(PendingEnterCopy {
                                event: ev,
                                exceptions: next_exceptions,
                                candidates,
                                held_counters: own_counters.clone(),
                                held_linked: linked.clone(),
                                choice_options: Vec::new(),
                            });
                            return Ok(());
                        }
                    }
                }
            }
        }
        held.extend(own_counters);
        // "When you do": the linked triggers of the copy effect that was applied last.
        let mut triggers = Vec::new();
        if choice.is_some() {
            triggers = linked;
        } else {
            triggers.extend(held_linked);
        }
        let entering = match &ev {
            PendingEvent::EntersBattlefield {
                object, controller, ..
            } => Some((*object, *controller)),
            _ => None,
        };
        if let PendingEvent::EntersBattlefield {
            counters, object, ..
        } = &mut ev
        {
            for (counter, count) in held {
                let qty = self.eval_enters_count(&count, *object);
                counters.push((counter, qty));
            }
        }
        // The copied permanent's own "enters with" effects apply to the copy (rule 614.12).
        if choice.is_some()
            && let Some((object, _)) = entering
        {
            for r in collect_active_replacement_effects(self, None) {
                if enter_tier(&r) == 0
                    && r.source == object
                    && replacement_applies_to_event(self, &r, &ev)
                {
                    apply_replacement_to_event(self, r.id, &mut ev);
                }
            }
        }
        self.pending_request = None;
        self.continue_enters(ev);
        if let Some((object, controller)) = entering {
            for t in triggers {
                if let mtg_ir::ContinuousModification::LinkedTrigger { ability } = t {
                    self.pending_triggers.push(crate::triggers::PendingTrigger {
                        source_group_id: object,
                        source_card_id: None,
                        source_snapshot: None,
                        ability_index: 0,
                        ability: *ability,
                        controller,
                        trigger_context: Default::default(),
                        qty: Qty::ONE,
                        ordered: false,
                        x_value: None,
                        granter: None,
                        copy_link: None,
                    });
                }
            }
        }
        self.after_enter_answer();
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
                self.pending_request = None;
                self.execute_final_event(final_ev);
                self.resume_after_replacement();
            }
            Err(next_choice) => self.ask_replacement_choice(*next_choice),
        }
        self.decision_log
            .push(Decision::ChooseReplacement { option_index });
        Ok(())
    }

    /// Asks about the next event that waits, or lets the spell or ability that caused the events
    /// go on (rule 608.2c).
    pub(crate) fn resume_after_replacement(&mut self) {
        if self.pending_request.is_some() {
            return;
        }
        if self.pending_replacement.is_none() && !self.queued_replacements.is_empty() {
            let next = self.queued_replacements.remove(0);
            self.ask_replacement_choice(next);
        } else {
            self.after_enter_answer();
        }
    }

    /// Forgets the choices of a player who left the game (rule 800.4a).
    pub(crate) fn drop_replacement_choices(&mut self, seat: usize) {
        self.queued_replacements.retain(|r| r.seat != seat);
        if self
            .pending_replacement
            .as_ref()
            .is_some_and(|r| r.seat == seat)
        {
            self.pending_replacement = None;
            if matches!(
                self.pending_request,
                Some(DecisionRequest::ChooseReplacement { .. })
            ) {
                self.pending_request = None;
            }
            self.resume_after_replacement();
        }
    }
}

/// What a prevention shield with a chosen source of damage applies to (rule 609.7a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShieldSource {
    /// The permanent or spell that was chosen. A permanent spell that resolves hands this on to
    /// the permanent it becomes.
    pub group: GroupId,
    /// The shield is used up by the first damage it prevents ("the next time ...").
    pub single_use: bool,
}

impl Game {
    /// The permanents and the spells on the stack that can be chosen as a source of damage, with
    /// the properties a shield asks for (rule 609.7a). A source need not be able to deal damage.
    pub(crate) fn damage_source_options(&self, filter: Option<&Filter>) -> Vec<GroupId> {
        let mut options = Vec::new();
        let candidates = self.battlefield.groups.iter().chain(
            self.stack
                .runs
                .iter()
                .filter(|g| !matches!(g.state.kind, crate::object::ObjectKind::Ability(_))),
        );
        for group in candidates {
            let matches = match filter {
                None => true,
                Some(f) => {
                    let chars = self.compute_characteristics(group);
                    self.chars_match(&chars, group, f, group.id, chars.controller)
                }
            };
            if matches {
                options.push(group.id);
            }
        }
        // An object that an ability on the stack refers to can be chosen after it is gone
        // (rule 120.7). The ability stands for it. A shield that asks for a quality of the
        // source does not offer these.
        if filter.is_none() {
            let mut gone = Vec::new();
            for group in &self.stack.runs {
                let crate::object::ObjectKind::Ability(ability) = &group.state.kind else {
                    continue;
                };
                let source = ability.source_group_id;
                if self.battlefield.find(source).is_none()
                    && self.stack.find(source).is_none()
                    && !gone.contains(&source)
                {
                    gone.push(source);
                    options.push(group.id);
                }
            }
        }
        options
    }

    /// Answers the question about which source of damage a shield applies to, and makes the
    /// shield (rule 609.7a).
    pub(crate) fn apply_choose_damage_source(
        &mut self,
        source: GroupId,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseDamageSource { seat, options, .. }) =
            self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing a source of damage".to_string(),
            ));
        };
        if !options.contains(&source) {
            return Err(DecisionError::InvalidDecision(
                "That is not a source that can be chosen".to_string(),
            ));
        }
        let Some(mut res) = self.pending_resolution.take() else {
            return Err(DecisionError::InvalidDecision(
                "No effect is waiting for a source".to_string(),
            ));
        };
        let chosen = source;
        // An ability chosen on the stack stands for its source (rule 120.7).
        let source = match self.stack.find(source).map(|g| &g.state.kind) {
            Some(crate::object::ObjectKind::Ability(ability)) => ability.source_group_id,
            _ => source,
        };
        if let Some(shield) = res.context.pending_shield.take() {
            // The shield watches one object, not the others that are equal to it.
            let source = self.pin(ZoneId::Battlefield, source).unwrap_or(source);
            let id = self.gen_replacement_id();
            let single_use = shield.amount.is_none();
            self.add_replacement_effect(ReplacementEffectRecord {
                id,
                source: shield.creator,
                source_name: shield.source_name,
                controller: seat,
                effect: mtg_ir::replacement::ReplacementEffect {
                    is_self: false,
                    condition: None,
                    kind: ReplacementKind::Damage {
                        source_filter: shield.source_filter,
                        target_filter: Some(shield.target),
                        is_combat: None,
                        modification: match &shield.amount {
                            Some(q) => DamageModification::PreventNext(Value::Fixed(q.clone())),
                            None => DamageModification::PreventAll,
                        },
                    },
                },
                duration: mtg_ir::continuous::EffectDuration::UntilEndOfTurn,
                remaining_shield: shield.amount,
            });
            self.shield_sources.push((
                id,
                ShieldSource {
                    group: source,
                    single_use,
                },
            ));
        }
        self.pending_request = None;
        self.decision_log
            .push(Decision::ChooseDamageSource { source: chosen });
        self.pending_resolution = Some(res);
        self.continue_resolution();
        self.release_pins();
        Ok(())
    }
}

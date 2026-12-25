use crate::catalog::TokenDef;
use crate::combat::CombatMove;
use crate::continuous::{ContinuousEffectRecord, EffectFilter};
use crate::decision::DecisionRequest;
use crate::decision::{Decision, DecisionError};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::object::{Group, GroupId, ObjectState, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::Filter;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::EffectDuration;
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::replacement::{
    AsEntersChoice, DamageModification, DrawReplacementAction, LifeGainModification,
    ReplacementEffect, ReplacementKind,
};
use mtg_ir::trigger::{DamageTargetFilter, PlayerFilter, StepPattern};
use mtg_ir::zone::ZoneKind;

/// Names a replacement effect for as long as it exists. An effect that a spell or ability
/// created keeps the id it got then. The effect of a static ability exists while its source
/// has that ability, so its id is the source and the ability.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReplacementId {
    Created(u64),
    Static { source: GroupId, ability: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplacementEffectRecord {
    pub id: ReplacementId,
    pub source: GroupId,
    pub source_name: String,
    pub controller: usize,
    pub effect: ReplacementEffect,
    pub duration: EffectDuration,
    pub remaining_shield: Option<Qty>,
}

/// Counters a permanent enters with. They are counted as it enters, after the choices made as
/// it enters (rule 614.12), and then changed by the effects that change their number, in the
/// order those effects applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnterCounters {
    pub kind: CounterKind,
    pub count: Value,
    pub changes: Vec<mtg_ir::replacement::CounterModification>,
}

impl EnterCounters {
    pub fn new(kind: CounterKind, count: Value) -> Self {
        Self {
            kind,
            count,
            changes: Vec::new(),
        }
    }
}

const MOST_ASKING_TOKENS: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnterAsk {
    Amplify(Value),
    Devour {
        filter: Filter,
        count: Value,
    },
    Unleash,
    Tribute {
        count: Value,
        opponent: Option<usize>,
    },
    Riot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingEvent {
    EntersBattlefield {
        object: GroupId,
        controller: usize,
        tapped: bool,
        counters: Vec<EnterCounters>,
        as_enters_choice: Option<AsEntersChoice>,
        chosen: Option<mtg_ir::ChosenValue>,
        asks: Vec<EnterAsk>,
    },
    ZoneChange {
        object: GroupId,
        from: ZoneId,
        to: ZoneId,
        qty: Qty,
        under: Option<usize>,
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
        qty: Qty,
    },
    CreateTokens {
        seat: usize,
        definition: TokenDef,
        back_up: bool,
        qty: Qty,
    },
    LifeGain {
        player: usize,
        amount: Qty,
    },
    PutCounters {
        object: GroupId,
        controller: usize,
        counter: CounterKind,
        count: Qty,
        qty: Qty,
    },
    ManaProduced {
        seat: usize,
        source: GroupId,
        tapped: Qty,
        mana: Vec<ProducedMana>,
        snow: Qty,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProducedMana {
    pub color: mtg_ir::mana::ManaColor,
    pub qty: Qty,
    pub restriction: Option<mtg_ir::mana_production::ManaRestriction>,
}

impl PendingEvent {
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
                TargetChoice::Skipped => 0,
            },
            Self::CreateTokens { seat, .. } => *seat,
            Self::LifeGain { player, .. } => *player,
            Self::PutCounters { controller, .. } => *controller,
            Self::ManaProduced { seat, .. } => *seat,
        }
    }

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
                ..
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
                back_up: _,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingEnterCopy {
    pub event: PendingEvent,
    pub exceptions: Vec<mtg_ir::ContinuousModification>,
    pub candidates: Vec<GroupId>,
    pub choice_options: Vec<mtg_ir::ChosenValue>,
    pub held_counters: Vec<(mtg_ir::obj_ref::CounterKind, mtg_ir::Value)>,
    pub held_linked: Vec<mtg_ir::ContinuousModification>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingReplacementChoice {
    pub seat: usize,
    pub event: PendingEvent,
    pub candidate_ids: Vec<ReplacementId>,
    pub applied_ids: Vec<ReplacementId>,
}

pub fn collect_active_replacement_effects(
    game: &Game,
    _self_object: Option<(GroupId, &TokenDef)>,
) -> Vec<ReplacementEffectRecord> {
    let mut records = game.replacement_effects.clone();

    for group in &game.battlefield.groups {
        let chars = game.compute_characteristics(group);
        for (ab_index, ab) in chars.iter_abilities().enumerate() {
            if let Some(sa) = crate::keywords::static_ability(ab) {
                if let Some(ref repl) = sa.replacement {
                    if let Some(ref cond) = sa.condition {
                        let mut temp_chars = std::collections::HashMap::new();
                        temp_chars.insert(
                            group.id,
                            crate::continuous::ComputedCharacteristics::clone(&chars),
                        );
                        if !crate::layers::eval_condition(
                            cond,
                            chars.controller,
                            group.id,
                            &game.player_facts(),
                            &game.battlefield.groups,
                            &temp_chars,
                        ) {
                            continue;
                        }
                    }
                    records.push(ReplacementEffectRecord {
                        id: ReplacementId::Static {
                            source: group.id,
                            ability: ab_index,
                        },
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

    records.extend(
        game.replacements_leaving
            .iter()
            .filter(|record| game.battlefield.find(record.source).is_none())
            .cloned(),
    );
    records
}

fn replacement_granter(game: &Game, rec: &ReplacementEffectRecord) -> Option<GroupId> {
    let ReplacementId::Static { source, ability } = rec.id else {
        return None;
    };
    let group = game.battlefield.find(source)?;
    game.compute_characteristics(group)
        .ability_granter(ability)
        .filter(|granter| *granter != source)
}

fn replacement_copy_link(game: &Game, rec: &ReplacementEffectRecord) -> Option<u64> {
    let ReplacementId::Static { source, ability } = rec.id else {
        return None;
    };
    let group = game.battlefield.find(source)?;
    game.compute_characteristics(group).ability_copy(ability)
}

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
            | ReplacementKind::Mill { .. }
            | ReplacementKind::LifeGain { .. }
            | ReplacementKind::Counters { .. }
            | ReplacementKind::DieRoll { .. }
            | ReplacementKind::ManaProduction { .. } => true,
            _ => false,
        };
    let ability_copies = match rec.id {
        ReplacementId::Static { source, ability } => game
            .battlefield
            .find(source)
            .map_or(1, |g| {
                game.compute_characteristics(g).ability_copies(ability)
            })
            .max(1) as usize,
        ReplacementId::Created(_) => 1,
    };
    if !stacks || matches!(rec.id, ReplacementId::Created(_)) {
        return ability_copies.min(MAX_REPLACEMENT_COPIES);
    }
    game.battlefield
        .find(rec.source)
        .map_or(1, |g| g.copies() as usize)
        .saturating_mul(ability_copies)
        .min(MAX_REPLACEMENT_COPIES)
}

const MAX_REPLACEMENT_COPIES: usize = 1024;
const MOST_SHIELDED_SINGLES: usize = 32;

impl Game {
    pub(crate) fn separate_to_shield(&mut self, pile: GroupId) -> Vec<GroupId> {
        let mut shielded: Vec<GroupId> = Vec::new();
        while shielded.len() < MOST_SHIELDED_SINGLES && !shielded.contains(&pile) {
            let Some(single) = self.split_and_pin_one(ZoneId::Battlefield, pile) else {
                break;
            };
            shielded.push(single);
        }
        if !shielded.contains(&pile) {
            shielded.push(pile);
        }
        shielded
    }

    pub(crate) fn creatures_to_shield(
        &self,
        filter: &mtg_ir::Filter,
        source: GroupId,
        controller: usize,
    ) -> Vec<GroupId> {
        self.battlefield
            .groups
            .iter()
            .filter(|group| {
                let chars = self.compute_characteristics(group);
                chars.card_types.contains(&mtg_ir::CardType::Creature)
                    && self.chars_match(&chars, group, filter, source, controller)
            })
            .map(|group| group.id)
            .collect()
    }
}

pub fn is_damage_prevention_disabled(game: &Game) -> bool {
    let active = collect_active_replacement_effects(game, None);
    active
        .iter()
        .any(|r| matches!(r.effect.kind, ReplacementKind::DamageCantBePrevented))
}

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

/// Whether an effect exiles each card that would be put into a graveyard (rule 614.1a). A token
/// or a copy of a card is not a card (rules 111.6, 108.2b).
pub(crate) fn cards_are_exiled_instead_of_buried(game: &Game) -> bool {
    collect_active_replacement_effects(game, None)
        .iter()
        .any(|rec| {
            !rec.effect.is_self
                && matches!(
                    rec.effect.kind,
                    ReplacementKind::ZoneChange {
                        filter: None,
                        from: None,
                        to: ZoneKind::Graveyard,
                        replacement_to: ZoneKind::Exile,
                        ..
                    }
                )
        })
}

/// A self-replacement effect watches only its own source (rule 614.15). Any other effect
/// watches the objects its filter names, except its own source.
fn watches_object(
    rec: &ReplacementEffectRecord,
    object: GroupId,
    matches_filter: impl FnOnce() -> bool,
) -> bool {
    if rec.effect.is_self {
        object == rec.source
    } else {
        object != rec.source && matches_filter()
    }
}

/// Whether a permanent that is entering under `controller` matches the filter of an effect.
fn entering_matches(
    game: &Game,
    rec: &ReplacementEffectRecord,
    object: GroupId,
    controller: usize,
    filter: &Filter,
) -> bool {
    game.battlefield.find(object).is_some_and(|g| {
        let mut chars = std::sync::Arc::unwrap_or_clone(game.compute_characteristics(g));
        chars.controller = controller;
        game.chars_match(&chars, g, filter, rec.source, rec.controller)
    })
}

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
        ) => watches_object(rec, *object, || {
            filter
                .as_ref()
                .is_none_or(|f| entering_matches(game, rec, *object, *controller, f))
        }),
        (
            ReplacementKind::EntersWithCounters { filter, .. },
            PendingEvent::EntersBattlefield {
                object, controller, ..
            },
        ) => watches_object(rec, *object, || {
            filter
                .as_ref()
                .is_none_or(|f| entering_matches(game, rec, *object, *controller, f))
        }),
        (
            ReplacementKind::EntersUnderControl { filter, from },
            PendingEvent::EntersBattlefield {
                object, controller, ..
            },
        ) => {
            if !player_matches(rec.controller, from, *controller) {
                return false;
            }
            filter
                .as_ref()
                .is_none_or(|f| entering_matches(game, rec, *object, *controller, f))
        }
        (
            ReplacementKind::AsEntersChoose { .. }
            | ReplacementKind::Amplify { .. }
            | ReplacementKind::Tribute { .. }
            | ReplacementKind::Devour { .. }
            | ReplacementKind::Sunburst
            | ReplacementKind::BecomesDay,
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
                return *object == rec.source;
            }
            let Some(f) = filter else {
                return game
                    .snapshot_object(*object, *ev_from)
                    .is_some_and(|moved| {
                        matches!(moved.state.kind, crate::object::ObjectKind::Card(_))
                            && !moved.state.is_copy
                    });
            };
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
                        | DamageModification::Reduce(_)
                )
            {
                return false;
            }
            if let Some(req_combat) = is_combat {
                if *req_combat != *ev_combat {
                    return false;
                }
            }
            if matches!(
                modification,
                DamageModification::PreventAll | DamageModification::PreventNext(_)
            ) && rec.remaining_shield.as_ref() == Some(&Qty::ZERO)
                && game.shield_sources.iter().any(|(id, _)| *id == rec.id)
            {
                return false;
            }
            if let Some((_, chosen)) = game.shield_sources.iter().find(|(id, _)| *id == rec.id)
                && *source != chosen.group
            {
                return false;
            }
            if let Some((_, protected)) = game.shield_targets.iter().find(|(id, _)| *id == rec.id)
                && !target_is_object(target, *protected)
            {
                return false;
            }
            if rec.effect.is_self {
                return target_is_object(target, rec.source);
            }
            if let Some(f) = source_filter {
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
            ReplacementKind::TokenCreation {
                player, card_type, ..
            },
            PendingEvent::CreateTokens {
                seat, definition, ..
            },
        ) => {
            player_matches(rec.controller, player, *seat)
                && card_type.is_none_or(|ct| definition.card_types.contains(&ct))
        }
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
                    game.battlefield.find(*source).is_some_and(|g| {
                        game.state_matches_filter(&g.state, f, Some(rec.source), rec.controller)
                    })
                })
        }
        _ => false,
    }
}

pub(crate) fn change_counter_count(
    count: &Qty,
    modification: mtg_ir::replacement::CounterModification,
) -> Qty {
    if !count.is_positive() {
        return count.clone();
    }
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

pub(crate) fn player_matches_seat(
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
        PlayerFilter::Enchanted => false,
    }
}

fn describe_replacement(kind: &ReplacementKind) -> String {
    match kind {
        ReplacementKind::EntersTapped { .. } => "Permanents enter tapped".into(),
        ReplacementKind::BecomesDay => "It becomes day as it enters".into(),
        ReplacementKind::EntersWithCounters { .. } => "Permanents enter with counters".into(),
        ReplacementKind::AsEntersChoose { .. } => "A choice as the permanent enters".into(),
        ReplacementKind::Amplify { .. }
        | ReplacementKind::Tribute { .. }
        | ReplacementKind::Devour { .. }
        | ReplacementKind::Sunburst => "Permanents enter with counters".into(),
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
        ReplacementKind::Mill { .. } => "More cards are milled".into(),
        ReplacementKind::ManaProduction { .. } => "More mana is produced".into(),
        ReplacementKind::LifeGain { .. } => "The life gained changes".into(),
        ReplacementKind::Counters { .. } => "The number of counters changes".into(),
        ReplacementKind::CantHappen { .. } => "Something can't happen".into(),
        ReplacementKind::PayLifeExileTop { .. } => "Life is not paid".into(),
        ReplacementKind::AsTurnedFaceUp { .. } => "Counters as it is turned face up".into(),
        ReplacementKind::AsTurnedFaceUpAttach { .. } => "Attached as it is turned face up".into(),
        ReplacementKind::AsTransformsGetEmblem { .. } => "An emblem as it transforms".into(),
        ReplacementKind::RadiationGain => "Life is gained from radiation".into(),
        ReplacementKind::SkipPart { .. } => "The step or phase is skipped".into(),
        ReplacementKind::CoinFlip { .. } => "The coin flip changes".into(),
        ReplacementKind::DieRoll { .. } => "The die roll changes".into(),
        ReplacementKind::SearchLibraryTop { count, .. } => {
            format!("Searches the top {count} cards instead")
        }
    }
}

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

pub fn apply_replacement_to_event(
    game: &mut Game,
    rec_id: ReplacementId,
    event: &mut PendingEvent,
) {
    if game.activity.is_some()
        && let ReplacementId::Static { source, ability } = rec_id
    {
        game.record_static_rule_hit_by_group(source, ability);
    }
    let active = collect_active_replacement_effects(game, None);
    let Some(rec) = active.into_iter().find(|r| r.id == rec_id) else {
        return;
    };

    match (&rec.effect.kind, &mut *event) {
        (ReplacementKind::EntersTapped { .. }, PendingEvent::EntersBattlefield { tapped, .. }) => {
            *tapped = true;
        }
        (
            ReplacementKind::EntersWithCounters { counter, count, .. },
            PendingEvent::EntersBattlefield { counters, .. },
        ) => {
            counters.push(EnterCounters::new(*counter, count.clone()));
        }
        (ReplacementKind::BecomesDay, PendingEvent::EntersBattlefield { .. }) => {
            if game.day_night.is_none() {
                game.set_day_night(crate::day_night::DayNight::Day);
            }
        }
        (ReplacementKind::Amplify { count }, PendingEvent::EntersBattlefield { asks, .. }) => {
            asks.push(EnterAsk::Amplify(count.clone()))
        }
        (ReplacementKind::Tribute { count }, PendingEvent::EntersBattlefield { asks, .. }) => {
            asks.push(EnterAsk::Tribute {
                count: count.clone(),
                opponent: None,
            });
        }
        (
            ReplacementKind::Devour { filter, count },
            PendingEvent::EntersBattlefield { asks, .. },
        ) => asks.push(EnterAsk::Devour {
            filter: filter.clone(),
            count: count.clone(),
        }),
        (
            ReplacementKind::Sunburst,
            PendingEvent::EntersBattlefield {
                object, counters, ..
            },
        ) => {
            let counter = game.sunburst_counter(*object);
            counters.push(EnterCounters::new(counter, Value::ColorsSpentToCast));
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
            if *replacement_to == ZoneKind::Exile && game.battlefield.find(rec.source).is_some() {
                let grant = replacement_granter(game, &rec);
                let copy = replacement_copy_link(game, &rec);
                let source = game
                    .split_and_pin_one(ZoneId::Battlefield, rec.source)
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
            for entering in counters.iter_mut() {
                entering.changes.push(*modification);
            }
        }
        (
            ReplacementKind::ManaProduction { multiplier, .. },
            PendingEvent::ManaProduced { mana, snow, .. },
        ) => {
            let times = Qty::from(i64::from(*multiplier));
            for m in mana.iter_mut() {
                m.qty = m.qty.clone() * times.clone();
            }
            *snow = snow.clone() * times;
        }
        (
            ReplacementKind::LifeGain { modification, .. },
            PendingEvent::LifeGain { player, amount },
        ) => match modification {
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
            LifeGainModification::DrawThatMany => {
                let draw = PendingEvent::Draw {
                    player: *player,
                    count: amount.to_usize().unwrap_or(0),
                    step: None,
                    action: None,
                };
                *event = draw;
            }
        },
        _ => {}
    }
}

/// The effect to apply first when every order of the effects gives the same damage.
fn first_of_equal_orders(effects: &[ReplacementEffectRecord]) -> Option<ReplacementId> {
    let changes: Option<Vec<&DamageModification>> = effects
        .iter()
        .map(|record| match &record.effect.kind {
            ReplacementKind::Damage { modification, .. } => Some(modification),
            _ => None,
        })
        .collect();
    let changes = changes?;
    let first = changes.first()?;
    if let Some(all) = changes
        .iter()
        .position(|change| matches!(change, DamageModification::PreventAll))
    {
        let only_amounts = changes.iter().all(|change| {
            matches!(
                change,
                DamageModification::PreventAll
                    | DamageModification::Reduce(_)
                    | DamageModification::Double
                    | DamageModification::Add(_)
            )
        });
        return only_amounts.then_some(effects[all].id);
    }
    let same = changes
        .iter()
        .all(|change| std::mem::discriminant(*change) == std::mem::discriminant(*first));
    let adds_up = matches!(
        first,
        DamageModification::Reduce(_) | DamageModification::Double | DamageModification::Add(_)
    );
    (same && adds_up).then_some(effects[0].id)
}

pub fn apply_replacement_chain(
    game: &mut Game,
    mut event: PendingEvent,
    mut applied_ids: Vec<ReplacementId>,
) -> Result<PendingEvent, Box<PendingReplacementChoice>> {
    if let PendingEvent::Damage {
        source,
        target,
        amount,
        ..
    } = &mut event
        && amount.is_positive()
        && !is_damage_prevention_disabled(game)
        && game.protection_prevents_damage(*target, *source)
    {
        *amount = Qty::ZERO;
    }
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

        let settled = match viable_candidates.as_slice() {
            [only] => Some(only.id),
            several => first_of_equal_orders(several),
        };
        if let Some(chosen) = settled {
            applied_ids.push(chosen);
            apply_replacement_to_event(game, chosen, &mut event);
        } else {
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

/// Puts the effect that is best for the affected player to apply first in front.
pub(crate) fn sort_for_the_affected_player(game: &Game, candidates: &mut [ReplacementId]) {
    let rank = |kind: &ReplacementKind| match kind {
        ReplacementKind::Damage { modification, .. } => match modification {
            DamageModification::PreventAll | DamageModification::PreventAllThenGainLife => 0,
            DamageModification::Reduce(_) => 1,
            DamageModification::RedirectToSource => 2,
            DamageModification::PreventNext(_) => 3,
            DamageModification::Double => 4,
            DamageModification::Add(_) => 5,
        },
        ReplacementKind::LifeGain { modification, .. } => match modification {
            LifeGainModification::Add(_) => 0,
            LifeGainModification::Double => 1,
            LifeGainModification::DrawThatMany => 2,
        },
        _ => 0,
    };
    let active = collect_active_replacement_effects(game, None);
    candidates.sort_by_key(|id| {
        active
            .iter()
            .find(|record| record.id == *id)
            .map_or(0, |record| rank(&record.effect.kind))
    });
}

/// Applies the effects without asking, in the order that is best for the affected player.
pub fn apply_replacement_chain_in_order(game: &mut Game, event: PendingEvent) -> PendingEvent {
    apply_replacement_chain_by(game, event, |_, choice| {
        choice.candidate_ids.first().copied()
    })
}

pub(crate) fn apply_replacement_chain_by(
    game: &mut Game,
    mut event: PendingEvent,
    mut pick: impl FnMut(&mut Game, &PendingReplacementChoice) -> Option<ReplacementId>,
) -> PendingEvent {
    let mut applied_ids = Vec::new();
    loop {
        match apply_replacement_chain(game, event, applied_ids) {
            Ok(done) => return done,
            Err(mut choice) => {
                sort_for_the_affected_player(game, &mut choice.candidate_ids);
                let first = pick(game, &choice);
                event = choice.event;
                applied_ids = choice.applied_ids;
                let Some(first) = first else {
                    return event;
                };
                applied_ids.push(first);
                apply_replacement_to_event(game, first, &mut event);
            }
        }
    }
}

impl Game {
    fn replacement_source_tile(&self, source: GroupId) -> Option<GroupId> {
        self.battlefield.find(source).map(|g| g.id)
    }

    fn ask_replacement_choice(&mut self, choice: PendingReplacementChoice) {
        if self.pending_replacement.is_some() {
            self.queued_replacements.push(choice);
            return;
        }
        self.pending_request = Some(self.replacement_request(&choice));
        self.pending_replacement = Some(choice);
    }

    pub(crate) fn replacement_request(&self, choice: &PendingReplacementChoice) -> DecisionRequest {
        let active = collect_active_replacement_effects(self, None);
        let options = choice
            .candidate_ids
            .iter()
            .map(|&cid| {
                let rec = active.iter().find(|r| r.id == cid);
                crate::decision::ReplacementOption {
                    description: rec
                        .map(|r| describe_replacement(&r.effect.kind))
                        .unwrap_or_default(),
                    source_name: rec.map(|r| r.source_name.clone()).unwrap_or_default(),
                    source: rec.and_then(|r| self.replacement_source_tile(r.source)),
                }
            })
            .collect();
        DecisionRequest::ChooseReplacement {
            seat: choice.seat,
            event: choice.event.to_game_event(),
            options,
        }
    }

    /// Remembers the effects of permanents that are about to leave in one event.
    pub(crate) fn hold_replacements_of(&mut self, leaving: &[GroupId]) {
        if leaving.len() < 2 {
            return;
        }
        let held = collect_active_replacement_effects(self, None)
            .into_iter()
            .filter(|record| {
                matches!(record.id, ReplacementId::Static { source, .. } if leaving.contains(&source))
                    && matches!(record.effect.kind, ReplacementKind::ZoneChange { .. })
                    && !record.effect.is_self
            });
        for record in held.collect::<Vec<_>>() {
            if !self.replacements_leaving.iter().any(|r| r.id == record.id) {
                self.replacements_leaving.push(record);
            }
        }
    }

    /// Ends the event of [`Self::hold_replacements_of`]. While a player still chooses the order
    /// of its effects, the event is not over.
    pub(crate) fn release_held_replacements(&mut self) {
        if self.pending_request.is_none() {
            self.replacements_leaving.clear();
        }
    }

    pub fn apply_and_execute_event(&mut self, mut event: PendingEvent) {
        self.exile_spell_cast_from_graveyard(&mut event);
        if let PendingEvent::LifeGain { player, .. } = &event
            && self.player_cant_gain_life(*player)
        {
            return;
        }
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

    pub fn execute_final_event(&mut self, mut event: PendingEvent) {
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
        self.exile_unearthed_instead(&mut event);
        let event = self.astrotorium_redirect(event);
        if let Some(event) = self.intercept_commander_zone_change(event) {
            self.execute_event_after_command_zone_choice(event);
        }
    }

    pub(crate) fn execute_event_after_command_zone_choice(&mut self, event: PendingEvent) {
        match event {
            PendingEvent::EntersBattlefield {
                object,
                controller,
                tapped,
                counters,
                chosen,
                ..
            } => {
                let pile = self
                    .battlefield
                    .find(object)
                    .map(|g| g.qty.clone())
                    .unwrap_or(Qty::ONE);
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
                for entering in counters {
                    self.put_entering_counters(object, controller, &pile, &entering);
                }
            }
            PendingEvent::ZoneChange {
                under,
                object,
                from,
                to,
                qty,
            } => {
                if to == ZoneId::Battlefield
                    && self.stays_as_an_aura_without_a_host(object, from, under)
                {
                    return;
                }
                let mut mover = object;
                let moved_group = match from {
                    ZoneId::Battlefield => {
                        self.note_left_battlefield(object);
                        let new_split_id = self.gen_group_id();
                        let g = self.battlefield.split_off(object, &qty, new_split_id);
                        if let Some(split) = &g {
                            mover = split.id;
                            self.lki.copy_snapshot_to_split(object, mover);
                            self.lki.copy_snapshot_to_split(object, new_split_id);
                            self.bump_characteristics_generation();
                            self.move_combat_members(object, CombatMove::Left(new_split_id), &qty);
                        }
                        g
                    }
                    ZoneId::Stack => {
                        let new_split_id = self.gen_group_id();
                        self.stack.split_off(object, &qty, new_split_id)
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
                        if matches!(to, ZoneId::Hand(_) | ZoneId::Library(_)) {
                            group.state.stickers.clear();
                        }
                    }
                    let mut landed: Option<GroupId> = None;
                    if matches!(to, ZoneId::Graveyard(_) | ZoneId::Library(_)) {
                        group.id = self.gen_group_id();
                    }
                    match to {
                        ZoneId::Exile => {
                            let exile_gid = self.gen_group_id();
                            group.state.held_by = self.exile_hold;
                            let mut exiled = Group::new(exile_gid, group.qty, group.state);
                            if !merged_components.is_empty() {
                                exiled = exiled
                                    .with_timestamp(crate::object::Stamp(self.gen_timestamp()));
                            }
                            landed =
                                Some(self.exile.insert_group(exiled, crate::PilePin::Unpinned));
                        }
                        ZoneId::Command => {
                            let command_gid = self.gen_group_id();
                            landed = Some(self.command.insert(
                                group.state,
                                group.qty,
                                crate::PilePin::Unpinned,
                                command_gid,
                            ));
                        }
                        ZoneId::Graveyard(owner) => {
                            self.note_graveyard_entry(owner, &group.state, &group.qty);
                            group.state.discarded = self.discarding;
                            self.players[owner].graveyard.push_top(group);
                            landed = self.players[owner].graveyard.top().map(|r| r.id);
                        }
                        ZoneId::Hand(owner) => {
                            let new_gid = self.gen_group_id();
                            landed = Some(self.players[owner].hand.insert(
                                group.state,
                                group.qty,
                                crate::PilePin::Unpinned,
                                new_gid,
                            ));
                        }
                        ZoneId::Library(owner) => {
                            self.players[owner].library.push_top(group);
                            landed = self.players[owner].library.top().map(|r| r.id);
                        }
                        ZoneId::Battlefield => {
                            if let Some(seat) = under {
                                group.state.controller = crate::object::PlayerId(seat);
                            }
                            let ctrl = group.state.controller.0;
                            let cannot_enter = from != ZoneId::Stack
                                && self.card_cannot_enter_battlefield(&group.state);
                            if self.players[ctrl].lost || cannot_enter {
                                match from {
                                    ZoneId::Battlefield => {
                                        self.battlefield.insert(
                                            group.state,
                                            group.qty,
                                            crate::PilePin::Unpinned,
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
                                            crate::PilePin::Unpinned,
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
                                        self.exile.insert(
                                            group.state,
                                            group.qty,
                                            crate::PilePin::Unpinned,
                                            object,
                                        );
                                    }
                                    ZoneId::Command => {
                                        self.command.insert(
                                            group.state,
                                            group.qty,
                                            crate::PilePin::Unpinned,
                                            object,
                                        );
                                    }
                                }
                                return;
                            }
                            group.state.summoning_sick = true;
                            group.state.tapped = false;
                            self.prepare_entering_state(&mut group.state, ctrl);
                            let new_gid = self.gen_group_id();
                            let actual_gid = self.battlefield.insert(
                                group.state,
                                group.qty,
                                crate::PilePin::Pinned,
                                new_gid,
                            );
                            self.bump_characteristics_generation();
                            landed = Some(actual_gid);
                            self.apply_enters_battlefield_replacements(actual_gid, ctrl);
                        }
                        _ => {}
                    }
                    if let Some(group) = landed {
                        self.lki.record_move(object, to, group);
                        self.lki.record_move(mover, to, group);
                    }
                    let mut other_parts: Vec<(ZoneId, GroupId)> = Vec::new();
                    if let Some(info) = melded_partner {
                        other_parts.extend(self.place_meld_partner(&info, meld_owner, to));
                    }
                    if !merged_components.is_empty() {
                        other_parts.extend(self.place_merged(
                            &merged_components,
                            meld_owner,
                            to,
                            merged_top_is_token,
                            landed,
                        ));
                    }
                    if !other_parts.is_empty() {
                        self.lki.record_other_parts(object, other_parts.clone());
                        self.lki.record_other_parts(mover, other_parts);
                    }
                    if to == ZoneId::Exile
                        && let Some(group) = landed
                    {
                        self.link_replaced_exile(object, &qty, group);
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
                }
            }
            PendingEvent::Draw {
                player,
                count,
                action,
                ..
            } => match action {
                None => self.raw_draw_cards(player, count),
                Some(DrawReplacementAction::Skip) => {}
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
                        self.exile
                            .insert(g.state, g.qty, crate::PilePin::Unpinned, gid);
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
                    if let TargetChoice::Object(gid) = target
                        && self.consume_shield_counter(gid, &qty)
                        && !is_damage_prevention_disabled(self)
                    {
                        return;
                    }
                    match target {
                        TargetChoice::Skipped => {}
                        TargetChoice::Player(p) => {
                            self.note_damage_taken(p.0, &amount);
                            if self.infects_for(source).is_some() {
                                self.give_player_counters(p.0, CounterKind::Poison, &amount);
                            } else if !self.player_cant_lose_life(p.0) {
                                self.players[p.0].life -= &amount;
                                self.record_life_change(p.0, -&amount);
                                self.push_life_lost(p.0, &amount);
                            }
                            if is_combat {
                                self.give_toxic_poison(source, p.0, &Qty::ONE);
                                self.record_commander_damage(source, p.0, &amount);
                                self.note_types_that_damaged_a_player(source);
                                self.note_freerunning_damage(source);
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
                            } else if let Some(by) = self.withers_for(source) {
                                self.wither_creature(gid, &qty, &amount, by, deathtouch)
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
                back_up,
                qty,
            } => {
                if !qty.is_positive() || self.players[seat].lost {
                    return;
                }
                let mut state = ObjectState::new_token(definition.clone(), PlayerId(seat));
                state.current_face = usize::from(back_up);
                let gid = self.gen_group_id();
                let actual_gid =
                    self.battlefield
                        .insert(state, qty.clone(), crate::PilePin::Pinned, gid);
                self.bump_characteristics_generation();
                if qty > Qty::ONE && self.each_asks_as_it_enters(actual_gid) {
                    self.battlefield.split_off(actual_gid, &qty, gid);
                    let copies = qty.to_usize().unwrap_or(MOST_ASKING_TOKENS);
                    for _ in 0..copies.min(MOST_ASKING_TOKENS) {
                        self.execute_final_event(PendingEvent::CreateTokens {
                            seat,
                            definition: definition.clone(),
                            back_up,
                            qty: Qty::ONE,
                        });
                    }
                    return;
                }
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
                self.game_events.push(GameEvent {
                    kind: GameEventKind::ZoneChange {
                        object: actual_gid,
                        from: ZoneId::Command,
                        to: ZoneId::Battlefield,
                    },
                    qty,
                });
            }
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
                let old_lore = self.lore_counters_on(object);
                if let Some(changed) = self.modify_battlefield_state(object, &qty, |state| {
                    *state.counters.entry(counter).or_insert(Qty::ZERO) += &count;
                }) {
                    if counter == CounterKind::Lore {
                        self.reach_chapters(changed, old_lore, &qty);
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
                self.record_life_change(player, amount.clone());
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

    pub(crate) fn eval_enters_count(&self, value: &Value, object: GroupId) -> Qty {
        match value {
            Value::Fixed(q) => q.clone(),
            Value::TimesKicked { with } => Qty::from(u64::from(
                self.source_times_kicked(Some(object), with.as_deref()),
            )),
            Value::X => self
                .battlefield
                .find(object)
                .and_then(|g| g.state.x_value.clone())
                .unwrap_or(Qty::ZERO),
            Value::OtherSpellsCastThisTurn => self.other_spells_cast_this_turn(),
            Value::SpellsCastBefore => self.spells_cast_before(Some(object)),
            Value::PermanentsBuriedThisTurn => self.permanents_buried_this_turn(),
            Value::ColorsSpentToCast => self.colors_spent_to_cast(Some(object)),
            Value::Devoured(filter) => self.devoured_by(Some(object), filter),
            Value::VotesFor(choice) => self.votes_for(choice),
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
            Value::ExcessDamage
            | Value::LifeLostThisWay
            | Value::OpponentsAttackedThisCombat
            | Value::StickerStat(_)
            | Value::CreaturesBlocking { .. }
            | Value::LinkedExiled(_) => Qty::ZERO,
            Value::ChosenAmount => Qty::ZERO,
            Value::EventAmount
            | Value::Property { .. }
            | Value::Count(_)
            | Value::DieResult
            | Value::StoredDieSum => Qty::ONE,
        }
    }

    pub fn apply_enters_battlefield_replacements(&mut self, gid: GroupId, controller: usize) {
        let with_counter = self.enters_with_counter.take();
        if !self.enter_hold && self.pending_enter_copy.is_none() && self.enter_queue.is_empty() {
            self.entering_together.clear();
        }
        self.entering_together.push(gid);
        self.enter_with(gid, controller, with_counter);
    }

    fn enter_with(
        &mut self,
        gid: GroupId,
        controller: usize,
        with_counter: Option<mtg_ir::CounterKind>,
    ) {
        if self.enter_hold || self.pending_enter_copy.is_some() {
            self.enter_queue.push((gid, controller, with_counter));
            return;
        }
        self.enter_with_back_face_up(gid);
        let mut ev = PendingEvent::EntersBattlefield {
            object: gid,
            controller,
            tapped: false,
            counters: with_counter
                .map(|kind| EnterCounters::new(kind, Value::Fixed(Qty::ONE)))
                .into_iter()
                .collect(),
            as_enters_choice: None,
            chosen: None,
            asks: Vec::new(),
        };

        let mut active = collect_active_replacement_effects(self, None);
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

    pub(crate) fn enter_together(&mut self, moves: impl FnOnce(&mut Self)) {
        if self.pending_enter_copy.is_none() && self.enter_queue.is_empty() {
            self.entering_together.clear();
        }
        self.enter_hold = true;
        moves(self);
        self.enter_hold = false;
        self.resume_entering();
    }

    pub(crate) fn resume_entering(&mut self) {
        while self.pending_enter_copy.is_none() && !self.enter_hold && !self.enter_queue.is_empty()
        {
            let (gid, controller, with_counter) = self.enter_queue.remove(0);
            if self.battlefield.find(gid).is_some() {
                self.enter_with(gid, controller, with_counter);
            }
        }
    }

    pub(crate) fn after_enter_answer(&mut self) {
        if self.pending_request.is_none() {
            self.resume_entering();
        }
        if self.pending_request.is_none() && self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
    }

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
                under: None,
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

    /// The counters that a planeswalker, a battle or a Saga enters with because of its loyalty,
    /// its defense or its subtype (rules 306.5b, 310.4b, 715.3a). They are known once it is
    /// settled what the permanent enters as a copy of (rule 707.5).
    pub(crate) fn counters_of_the_type_line(&self, gid: GroupId) -> Vec<EnterCounters> {
        let Some(group) = self.battlefield.find(gid) else {
            return Vec::new();
        };
        let chars = self.compute_characteristics(group);
        let mut counters = Vec::new();
        if let Some(loyalty) = chars.loyalty {
            let count = crate::keywords::compleated::loyalty_entered_with(
                &chars.keywords,
                &group.state,
                loyalty,
            );
            counters.push(EnterCounters::new(
                CounterKind::Loyalty,
                Value::Fixed(count),
            ));
        }
        if let Some(defense) = chars.defense {
            counters.push(EnterCounters::new(
                CounterKind::Defense,
                Value::Fixed(Qty::from(i64::from(defense))),
            ));
        }
        if chars.subtypes.iter().any(|s| s == "Saga") {
            counters.push(EnterCounters::new(
                CounterKind::Lore,
                Value::Fixed(Qty::ONE),
            ));
        }
        counters
    }

    pub(crate) fn put_entering_counters(
        &mut self,
        object: GroupId,
        controller: usize,
        pile: &Qty,
        entering: &EnterCounters,
    ) {
        let counter = entering.kind;
        if self.permanent_blocks_counters(object, counter)
            || counter == CounterKind::Lore && self.ask_read_ahead(object, &entering.changes)
        {
            return;
        }
        let count = entering.changes.iter().fold(
            self.eval_enters_count(&entering.count, object),
            |n, change| change_counter_count(&n, *change),
        );
        let count = &count * &Qty::from(self.counters_put_factor(controller, counter));
        let before = self.lore_counters_on(object);
        self.modify_battlefield_state(object, pile, |state| {
            *state.counters.entry(counter).or_insert(Qty::ZERO) += &count;
        });
        if counter == CounterKind::Lore {
            self.reach_chapters(object, before, pile);
        }
        self.game_events.push(GameEvent {
            kind: GameEventKind::Counters {
                object,
                counter,
                count,
            },
            qty: pile.clone(),
        });
    }

    fn continue_enters(&mut self, mut ev: PendingEvent) {
        if let PendingEvent::EntersBattlefield {
            object, counters, ..
        } = &mut ev
        {
            counters.extend(self.counters_of_the_type_line(*object));
        }
        let mut active = collect_active_replacement_effects(self, None);
        active.sort_by_key(enter_tier);
        for r in active {
            if enter_tier(&r) != 3 {
                continue;
            }
            for _ in 0..replacement_copies(self, &r) {
                if !replacement_applies_to_event(self, &r, &ev) {
                    break;
                }
                apply_replacement_to_event(self, r.id, &mut ev);
            }
        }
        self.add_unleash_question(&mut ev);
        self.add_riot_questions(&mut ev);
        self.ask_enters_choices(ev);
    }

    pub(crate) fn ask_enters_choices(&mut self, mut ev: PendingEvent) {
        let PendingEvent::EntersBattlefield {
            object: gid,
            controller,
            ..
        } = ev
        else {
            return;
        };
        let Some(next) = self.ask_as_it_enters(ev) else {
            return;
        };
        ev = next;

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
                assists: None,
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

        if let PendingEvent::EntersBattlefield {
            as_enters_choice: Some(AsEntersChoice::ExileFromGraveyard { filter }),
            ..
        } = &ev
        {
            let options: Vec<GroupId> = self.players[controller]
                .graveyard
                .iter_top_to_bottom()
                .filter(|g| {
                    matches!(g.state.kind, crate::ObjectKind::Card(_))
                        && self.state_matches_filter(&g.state, filter, Some(gid), controller)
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
                    min_mana_value: 0,
                    min_cards: 0,
                    cost: false,
                    purpose: crate::decision::GraveyardCardsPurpose::Exile,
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

        let Some(ev) = self.ask_entering_protector(ev, gid, controller) else {
            return;
        };

        self.execute_final_event(ev);
    }

    fn enter_copy_candidates(
        &self,
        entering: GroupId,
        controller: usize,
        filter: Option<&Filter>,
    ) -> Vec<GroupId> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| g.id != entering && !self.entering_together.contains(&g.id))
            .filter(|g| match filter {
                Some(f) => self.matches_static_ability_filter(g, f, entering, controller),
                None => true,
            })
            .map(|g| g.id)
            .collect()
    }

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
            filter: EffectFilter::AppliedObjects,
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
            self.ask_enters_choices(ev);
            self.after_enter_answer();
            self.priority_player = Some(self.active_player);
            self.consecutive_passes = 0;
            return Ok(());
        }
        let mut held = pending.held_counters;
        let mut held_linked = pending.held_linked;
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
            held.clear();
            held_linked.clear();
            let art = self.art_source_of_object(chosen);
            if let Some(copiable) = self.copiable_values_of(chosen) {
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
        if let PendingEvent::EntersBattlefield { counters, .. } = &mut ev {
            for (counter, count) in held {
                counters.push(EnterCounters::new(counter, count));
            }
        }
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
        if self.pending_replacement.is_none() && self.order_combat_effects(option_index)? {
            self.pending_request = None;
            self.decision_log
                .push(Decision::ChooseReplacement { option_index });
            return Ok(());
        }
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

    pub(crate) fn resume_after_replacement(&mut self) {
        if self.pending_request.is_some() {
            return;
        }
        self.resume_waiting_draws();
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

    pub(crate) fn drop_replacement_choices(&mut self, seat: usize) {
        self.queued_replacements.retain(|r| r.seat != seat);
        if self.combat_effects.drop_question(seat) {
            self.pending_request = None;
        }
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShieldSource {
    pub group: GroupId,
    pub single_use: bool,
}

impl Game {
    pub(crate) fn damage_source_options(&self, filter: Option<&Filter>) -> Vec<GroupId> {
        let mut options = Vec::new();
        let candidates = self.battlefield.groups.iter().chain(
            self.stack
                .iter_top_to_bottom()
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
        if filter.is_none() {
            let mut gone = Vec::new();
            for group in self.stack.iter_top_to_bottom() {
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
        let source = match self.stack.find(source).map(|g| &g.state.kind) {
            Some(crate::object::ObjectKind::Ability(ability)) => ability.source_group_id,
            _ => source,
        };
        if let Some(shield) = res.context.take_shield() {
            let source = self
                .split_and_pin_one(ZoneId::Battlefield, source)
                .unwrap_or(source);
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

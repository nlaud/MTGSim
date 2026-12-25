use crate::ability_piles::{OnceKey, once_key, same_event_for};
use crate::catalog::CardType;
use crate::decision::{Decision, DecisionError};
use crate::decision::{DecisionRequest, TriggerGroupView};
use crate::events::{GameEvent, GameEventKind, TriggerContext};
use crate::game::Game;
use crate::keywords::{Source, triggered_abilities};
use crate::layers::FilterSource;
use crate::object::{
    AbilityKind, AbilityOnStack, Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice,
};
use crate::qty::Qty;
use crate::turn::Step;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::effect::Effect;
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::obj_ref::{ObjRef, PlayerRef, Value};
use mtg_ir::trigger::{
    AttackTargetFilter, Condition, DamageTargetFilter, EventPattern, PlayerFilter, StepPattern,
    Trigger, TriggeredAbility,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelayedTrigger {
    pub id: u64,
    pub source: GroupId,
    pub controller: usize,
    pub ability: TriggeredAbility,
    pub one_shot: bool,
    pub until_end_of_turn: bool,
    #[serde(default)]
    pub object: Option<Box<ObjectSnapshot>>,
    pub x_value: Option<Qty>,
    pub granter: Option<crate::granter::Granter>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantedTrigger {
    pub target: GroupId,
    pub ability: TriggeredAbility,
    pub until_end_of_turn: bool,
    #[serde(default)]
    pub granter: Option<crate::granter::Granter>,
}

/// The color that a triggered mana ability still asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorQuestion {
    pub request: Option<DecisionRequest>,
    pub restriction: Option<mtg_ir::mana_production::ManaRestriction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingTrigger {
    pub source_group_id: GroupId,
    pub source_card_id: Option<String>,
    pub source_snapshot: Option<Box<ObjectSnapshot>>,
    pub ability_index: usize,
    pub ability: TriggeredAbility,
    pub controller: usize,
    pub trigger_context: TriggerContext,
    pub qty: Qty,
    pub ordered: bool,
    pub x_value: Option<Qty>,
    pub granter: Option<crate::granter::Granter>,
    pub copy_link: Option<u64>,
}

impl PendingTrigger {
    /// Its effects with "that player" bound to the player its event names, so its targets are
    /// chosen among what that player controls (rule 603.3d). The ability keeps the printed
    /// effects, so its text stays the card's.
    pub(crate) fn bound_effects(&self) -> Vec<Effect> {
        let mut effects = self.ability.effects.clone();
        if let Some(seat) = self.trigger_context.triggering_player {
            for effect in &mut effects {
                mtg_ir::controlled_by::rewrite_controlled_by(effect, |player| {
                    (*player == PlayerRef::TriggeringPlayer)
                        .then(|| crate::resolution::controlled_by_seats(vec![seat]))
                });
            }
        }
        effects
    }

    /// A triggered ability is a mana ability when mana triggers it, it only adds mana, and it has
    /// no targets (rule 605.1b).
    pub(crate) fn is_mana_ability(&self) -> bool {
        matches!(
            self.ability.trigger,
            Trigger::Event {
                event: EventPattern::TappedForMana { .. },
                ..
            }
        ) && !self.ability.effects.is_empty()
            && self
                .ability
                .effects
                .iter()
                .all(|e| e.added_mana().is_some() && e.target_spec().is_none())
    }
}

/// The "at the beginning of" patterns a step matches: its own, and "first" or "second main
/// phase" for a main phase.
#[derive(Clone, Copy)]
struct StepPatterns {
    step: StepPattern,
    ordinal: Option<StepPattern>,
}

impl StepPatterns {
    fn matches(self, pattern: StepPattern) -> bool {
        pattern == self.step || Some(pattern) == self.ordinal
    }
}

/// A triggered ability of a permanent, with the object that granted it and the copy effect
/// that gave it, when there is one.
pub(crate) struct BattlefieldTrigger {
    pub index: usize,
    pub ability: TriggeredAbility,
    pub granter: Option<crate::granter::Granter>,
    pub copy_link: Option<u64>,
    pub copies: i32,
    pub times_paid: Option<u32>,
}

struct GraveyardArrival {
    card: GroupId,
    qty: Qty,
    at: usize,
    from_battlefield: bool,
}

fn late_arrivals(
    arrivals: &[GraveyardArrival],
    event: &GameEvent,
    at: usize,
) -> Vec<(GroupId, Qty)> {
    let leaves = matches!(
        event.kind,
        GameEventKind::Death { .. }
            | GameEventKind::ZoneChange {
                from: ZoneId::Battlefield,
                ..
            }
    );
    arrivals
        .iter()
        .filter(|a| leaves && (a.from_battlefield || a.at > at))
        .map(|a| (a.card, a.qty.clone()))
        .collect()
}

fn arrives_later(events: &[GameEvent], at: usize) -> Vec<GroupId> {
    let leaves = |event: &GameEvent| {
        matches!(
            event.kind,
            GameEventKind::Death { .. }
                | GameEventKind::Sacrificed { .. }
                | GameEventKind::ZoneChange {
                    from: ZoneId::Battlefield,
                    ..
                }
        )
    };
    let Some((event, later)) = events[at..].split_first() else {
        return Vec::new();
    };
    if !leaves(event) {
        return Vec::new();
    }
    later
        .iter()
        .filter_map(|event| match event.kind {
            GameEventKind::ZoneChange {
                object,
                to: ZoneId::Battlefield,
                ..
            } => Some(object),
            _ => None,
        })
        .collect()
}

impl Game {
    fn trigger_granter(
        &self,
        ability: &TriggeredAbility,
        source: Option<GroupId>,
    ) -> Option<crate::granter::Granter> {
        source
            .filter(|_| crate::granter::needs_granter(ability))
            .map(|id| self.granter_of_source(id))
    }

    pub(crate) fn battlefield_triggered_abilities(&self, index: usize) -> Vec<BattlefieldTrigger> {
        let group = &self.battlefield.groups[index];
        if !self.has_card_def(&group.state.kind) {
            return Vec::new();
        }
        let linked = self.with_characteristics(group, |c| {
            c.abilities
                .iter()
                .enumerate()
                .flat_map(|(index, entry)| {
                    triggered_abilities(&entry.ability)
                        .filter(|ability| crate::zone_abilities::functions_on_battlefield(ability))
                        .map(move |ability| {
                            (
                                index,
                                ability.into_owned(),
                                entry.granter,
                                entry.copy_link,
                                entry.copies,
                                crate::keywords::squad::times_paid(
                                    &group.state,
                                    &c.abilities,
                                    index,
                                ),
                            )
                        })
                })
                .collect::<Vec<_>>()
        });
        linked
            .into_iter()
            .map(
                |(index, ability, granter, copy_link, copies, times_paid)| BattlefieldTrigger {
                    granter: self.trigger_granter(&ability, granter),
                    index,
                    ability,
                    copy_link,
                    copies,
                    times_paid,
                },
            )
            .collect()
    }

    pub fn collect_triggers(&mut self) {
        self.check_state_triggers();
        self.detect_control_changes();
        self.end_effects_of_lost_sources();
        self.end_broken_pairs();
        self.release_held_exiles();
        self.release_held_phases();
        if self.game_events.is_empty() {
            return;
        }

        let events = std::mem::take(&mut self.game_events);
        self.note_permanents_entered(&events);
        for event in &events {
            debug_assert!(
                self.event_object_known(event),
                "{event:?} names an object that was never in its zone"
            );
        }
        if self.turn_events.0 != self.turn_number {
            self.turn_events.0 = self.turn_number;
            self.turn_events.1.clear();
        }
        self.turn_events.1.extend(events.iter().cloned());
        let mut left: Vec<(GroupId, Qty)> = Vec::new();
        for event in &events {
            if let GameEventKind::ZoneChange {
                object,
                from: ZoneId::Battlefield,
                ..
            } = &event.kind
            {
                match left.iter_mut().find(|(id, _)| id == object) {
                    Some((_, qty)) => *qty += &event.qty,
                    None => left.push((*object, event.qty.clone())),
                }
            }
        }
        let arrivals = self.graveyard_arrivals(&events);
        let mut once = HashSet::new();
        for (at, event) in events.iter().enumerate() {
            self.collect_inherent_event_triggers(event);
            self.collect_initiative_event_triggers(event);
            self.collect_earthbend_event_triggers(event);
            self.collect_speed_trigger(event);
            self.collect_siege_defeat_trigger(event);
            let late = late_arrivals(&arrivals, event, at);
            let absent = arrives_later(&events, at);
            self.collect_event_triggers(event, &left, &late, &absent, &mut once);
        }
    }

    pub(crate) fn collect_triggers_looking_back(&mut self, events: &[GameEvent]) {
        if self.turn_events.0 != self.turn_number {
            self.turn_events = (self.turn_number, Vec::new());
        }
        self.turn_events.1.extend(events.iter().cloned());
        let mut once = HashSet::new();
        for event in events {
            self.collect_event_triggers(event, &[], &[], &[], &mut once);
        }
    }

    fn collect_earthbend_event_triggers(&mut self, event: &GameEvent) {
        let GameEventKind::ZoneChange {
            object,
            from: ZoneId::Battlefield,
            to,
        } = &event.kind
        else {
            return;
        };
        let mut fired = Vec::new();
        self.earthbend_watches.retain(|w| {
            if w.object != *object {
                return true;
            }
            if matches!(to, ZoneId::Graveyard(_) | ZoneId::Exile) {
                fired.push(w.clone());
            }
            false
        });
        for w in fired {
            let snap = self.lki.get(w.object).cloned().map(Box::new);
            let ability = TriggeredAbility {
                trigger: Trigger::Event {
                    event: EventPattern::ZoneChange {
                        filter: Filter::SelfRef,
                        from: Some(mtg_ir::zone::ZoneKind::Battlefield),
                        to: None,
                    },
                    one_or_more: false,
                },
                effects: vec![Effect::ReturnEarthbent],
                optional: false,
                intervening_if: None,
                limit: None,
                functions_in: None,
            };
            self.try_add_pending_trigger(
                w.object,
                None,
                0,
                ability,
                w.controller,
                TriggerContext {
                    triggering_object: snap,
                    triggering_player: Some(w.controller),
                    amount: None,
                    damaged_object: None,
                },
                Qty::ONE,
                None,
                None,
            );
        }
    }

    fn collect_siege_defeat_trigger(&mut self, event: &GameEvent) {
        let GameEventKind::BattleDefeated { battle } = &event.kind else {
            return;
        };
        let Some(group) = self.battlefield.find(*battle) else {
            return;
        };
        let is_siege = self.with_characteristics(group, |c| {
            c.card_types.contains(&CardType::Battle)
                && c.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Siege"))
        });
        if !is_siege {
            return;
        }
        let controller = self.effective_controller(group);
        let card_id = match &group.state.kind {
            ObjectKind::Card(id) => Some(id.clone()),
            _ => None,
        };
        let ta = TriggeredAbility {
            trigger: Trigger::Event {
                event: EventPattern::BattleDefeated {
                    filter: Filter::SelfRef,
                },
                one_or_more: false,
            },
            effects: vec![
                Effect::Exile {
                    target: mtg_ir::effect::Affected::Ref(ObjRef::Source),
                    until: None,
                },
                Effect::CastExiled {
                    object: ObjRef::Result(0),
                    transformed: true,
                    without_paying: true,
                },
            ],
            optional: false,
            intervening_if: None,
            limit: None,
            functions_in: None,
        };
        self.try_add_pending_trigger(
            *battle,
            card_id,
            usize::MAX,
            ta,
            controller,
            TriggerContext {
                triggering_object: self
                    .snapshot_object(*battle, ZoneId::Battlefield)
                    .map(Box::new),
                triggering_player: None,
                amount: Some(Qty::ONE),
                damaged_object: None,
            },
            Qty::ONE,
            None,
            None,
        );
    }

    fn detect_control_changes(&mut self) {
        let mut now: std::collections::HashMap<GroupId, usize> = std::collections::HashMap::new();
        for g in &self.battlefield.groups {
            now.insert(g.id, self.effective_controller(g));
        }
        let mut changed: Vec<(GroupId, usize, usize)> = Vec::new();
        for (id, to) in &now {
            if let Some(from) = self.controllers_seen.get(id)
                && from != to
            {
                changed.push((*id, *from, *to));
            }
        }
        changed.sort();
        for (object, from, to) in changed {
            self.forget_echo(object);
            self.game_events.push(GameEvent {
                kind: GameEventKind::ControlLost { object, from, to },
                qty: Qty::ONE,
            });
        }
        self.controllers_seen = now;
    }

    pub(crate) fn resolve_mana_triggers(&mut self) {
        self.collect_triggers();
        let mut index = 0;
        while index < self.pending_triggers.len() {
            if !self.pending_triggers[index].is_mana_ability() {
                index += 1;
                continue;
            }
            let pt = self.pending_triggers.remove(index);
            self.resolve_triggered_mana_ability(&pt);
        }
    }

    /// Resolves a triggered mana ability at once, without the stack (rule 605.4a).
    fn resolve_triggered_mana_ability(&mut self, pt: &PendingTrigger) {
        let times = pt.qty.to_i64().unwrap_or(1).max(1);
        for _ in 0..times {
            let mut ctx = crate::resolution::ResolutionContext::new(pt.source_group_id, vec![]);
            ctx.trigger_context = Some(pt.trigger_context.clone());
            for eff in &pt.ability.effects {
                let asked_before = self.pending_request.take();
                self.execute_effect(eff, pt.controller, &mut ctx);
                if matches!(
                    self.pending_request,
                    Some(DecisionRequest::ChooseColorChoice { .. })
                ) {
                    self.color_questions.push(ColorQuestion {
                        request: self.pending_request.take(),
                        restriction: self.color_choice_restriction.take(),
                    });
                }
                if self.pending_request.is_none() {
                    self.pending_request = asked_before;
                }
            }
        }
    }

    pub(crate) fn next_color_question(&mut self) -> Option<DecisionRequest> {
        if self.color_questions.is_empty() {
            return None;
        }
        let question = self.color_questions.remove(0);
        self.color_choice_restriction = question.restriction;
        question.request
    }

    fn check_state_triggers(&mut self) {
        for g_idx in 0..self.battlefield.groups.len() {
            let (gid, ctrl, card_id, pile) = {
                let g = &self.battlefield.groups[g_idx];
                let cid = match &g.state.kind {
                    ObjectKind::Card(id) => Some(id.clone()),
                    _ => None,
                };
                (g.id, self.effective_controller(g), cid, g.qty.clone())
            };
            for trigger in self.battlefield_triggered_abilities(g_idx) {
                let (ab_idx, ta) = (trigger.index, &trigger.ability);
                let Trigger::State(cond) = &ta.trigger else {
                    continue;
                };
                let waiting =
                    self.pending_triggers
                        .iter()
                        .any(|pt| pt.source_group_id == gid && pt.ability_index == ab_idx)
                        || self.pending_trigger.as_ref().is_some_and(|pt| {
                            pt.source_group_id == gid && pt.ability_index == ab_idx
                        })
                        || self
                            .stack
                            .iter_top_to_bottom()
                            .any(|run| match &run.state.kind {
                                ObjectKind::Ability(a) => {
                                    a.source_group_id == gid && a.ability_index == Some(ab_idx)
                                }
                                _ => false,
                            });
                if waiting
                    || !self.evaluate_condition_from(
                        cond,
                        ctrl,
                        Some(gid),
                        &TriggerContext::default(),
                    )
                {
                    continue;
                }
                self.try_add_pending_trigger(
                    gid,
                    card_id.clone(),
                    ab_idx,
                    ta.clone(),
                    ctrl,
                    TriggerContext::default(),
                    &pile * &Qty::from(i64::from(trigger.copies)),
                    trigger.granter,
                    trigger.copy_link,
                );
            }
        }
        for src in self.off_battlefield_trigger_sources() {
            for ab in &src.abilities {
                let ab_idx = ab.face_ability_index;
                let ta = &ab.ability;
                let Trigger::State(cond) = &ta.trigger else {
                    continue;
                };
                let waiting = self
                    .pending_triggers
                    .iter()
                    .any(|pt| pt.source_group_id == src.gid && pt.ability_index == ab_idx)
                    || self.pending_trigger.as_ref().is_some_and(|pt| {
                        pt.source_group_id == src.gid && pt.ability_index == ab_idx
                    })
                    || self
                        .stack
                        .iter_top_to_bottom()
                        .any(|run| match &run.state.kind {
                            ObjectKind::Ability(a) => {
                                a.source_group_id == src.gid && a.ability_index == Some(ab_idx)
                            }
                            _ => false,
                        });
                if waiting
                    || !self.evaluate_condition_from(
                        cond,
                        src.controller,
                        Some(src.gid),
                        &TriggerContext::default(),
                    )
                {
                    continue;
                }
                self.try_add_pending_trigger(
                    src.gid,
                    src.card_id.clone(),
                    ab_idx,
                    ta.clone(),
                    src.controller,
                    TriggerContext::default(),
                    src.qty.clone(),
                    None,
                    None,
                );
            }
        }
    }

    pub fn check_step_triggers(&mut self, step: Step) {
        self.check_inherent_step_triggers(step);
        self.check_initiative_step_triggers(step);
        let step_pattern = match step {
            Step::Upkeep => StepPattern::BeginningOfUpkeep,
            Step::Draw => StepPattern::BeginningOfDraw,
            Step::PreCombatMain => StepPattern::BeginningOfPreCombatMain,
            Step::BeginningOfCombat => StepPattern::BeginningOfCombat,
            Step::EndOfCombat => StepPattern::EndOfCombat,
            Step::PostCombatMain => StepPattern::BeginningOfPostCombatMain,
            Step::EndStep => StepPattern::BeginningOfEndStep,
            _ => return,
        };
        let ordinal_pattern = if matches!(step, Step::PreCombatMain | Step::PostCombatMain) {
            self.turn_plan.main_phases += 1;
            match self.turn_plan.main_phases {
                1 => Some(StepPattern::BeginningOfFirstMain),
                2 => Some(StepPattern::BeginningOfSecondMain),
                _ => None,
            }
        } else {
            None
        };
        let patterns = StepPatterns {
            step: step_pattern,
            ordinal: ordinal_pattern,
        };
        if step == Step::Upkeep {
            self.upkeeps_begun += 1;
        }
        self.battlefield_step_triggers(patterns);
        if step == Step::Upkeep {
            self.settle_echo();
        }
        self.off_battlefield_step_triggers(step_pattern);
        self.delayed_step_triggers(patterns);
        self.granted_step_triggers(patterns);
    }

    fn battlefield_step_triggers(&mut self, patterns: StepPatterns) {
        for g_idx in 0..self.battlefield.groups.len() {
            let (gid, ctrl, card_id, pile) = {
                let g = &self.battlefield.groups[g_idx];
                let cid = match &g.state.kind {
                    ObjectKind::Card(id) => Some(id.clone()),
                    _ => None,
                };
                (g.id, self.effective_controller(g), cid, g.qty.clone())
            };

            for trigger in self.battlefield_triggered_abilities(g_idx) {
                let (ab_idx, ta) = (trigger.index, &trigger.ability);
                let (granter, copy_link) = (trigger.granter, trigger.copy_link);
                if let Trigger::Phase {
                    step: p_step,
                    whose,
                } = &ta.trigger
                {
                    if patterns.matches(*p_step) && self.step_belongs_to(whose, gid, ctrl) {
                        self.try_add_pending_trigger(
                            gid,
                            card_id.clone(),
                            ab_idx,
                            ta.clone(),
                            ctrl,
                            TriggerContext {
                                triggering_player: Some(self.active_player),
                                ..TriggerContext::default()
                            },
                            &pile * &Qty::from(i64::from(trigger.copies)),
                            granter,
                            copy_link,
                        );
                    }
                }
            }
        }
    }

    fn step_belongs_to(&self, whose: &PlayerFilter, source: GroupId, controller: usize) -> bool {
        match whose {
            PlayerFilter::Enchanted => self
                .battlefield
                .find(source)
                .is_some_and(|aura| aura.state.attached_to_player == Some(self.active_player)),
            _ => self.matches_player_filter(whose, controller, self.active_player),
        }
    }

    fn off_battlefield_step_triggers(&mut self, step_pattern: StepPattern) {
        for src in self.off_battlefield_trigger_sources() {
            for ab in &src.abilities {
                let ab_idx = ab.face_ability_index;
                let ta = &ab.ability;
                if let Trigger::Phase {
                    step: p_step,
                    whose,
                } = &ta.trigger
                    && *p_step == step_pattern
                    && self.matches_player_filter(whose, src.controller, self.active_player)
                {
                    self.try_add_pending_trigger(
                        src.gid,
                        src.card_id.clone(),
                        ab_idx,
                        ta.clone(),
                        src.controller,
                        TriggerContext::default(),
                        src.qty.clone(),
                        None,
                        None,
                    );
                }
            }
        }
    }

    fn delayed_step_triggers(&mut self, patterns: StepPatterns) {
        let mut fired_delayed = Vec::new();
        for (idx, dt) in self.delayed_triggers.iter().enumerate() {
            if let Trigger::Phase {
                step: p_step,
                whose,
            } = &dt.ability.trigger
            {
                if patterns.matches(*p_step)
                    && self.matches_player_filter(whose, dt.controller, self.active_player)
                {
                    fired_delayed.push((idx, dt.clone()));
                }
            }
        }

        for (idx, dt) in fired_delayed.into_iter().rev() {
            if dt.one_shot {
                self.delayed_triggers.remove(idx);
            }
            let ctx = self.delayed_trigger_context(&dt);
            let spell = dt.object.filter(|kept| kept.zone == ZoneId::Stack);
            self.try_add_pending_trigger(
                dt.source,
                None,
                0,
                dt.ability,
                dt.controller,
                ctx,
                Qty::ONE,
                None,
                None,
            );
            if let Some(pt) = self.pending_triggers.last_mut() {
                pt.x_value = dt.x_value;
                pt.granter = dt.granter;
                if let Some(spell) = spell {
                    pt.source_card_id = match &spell.state.kind {
                        ObjectKind::Card(card_id) => Some(card_id.clone()),
                        _ => None,
                    };
                    pt.source_snapshot = Some(spell);
                }
            }
        }
    }

    /// Notes a trigger that is limited to once each turn on the members of the pile that triggered.
    fn note_triggered(&mut self, source: GroupId, ability_index: usize, qty: &Qty) {
        let Some(pile) = self.battlefield.find(source) else {
            return;
        };
        if pile.state.triggers_this_turn.contains_key(&ability_index) {
            return;
        }
        let triggered = pile.qty.clone().min(qty.clone());
        self.modify_battlefield_state(source, &triggered, |state| {
            state.triggers_this_turn.insert(ability_index, 1);
        });
    }

    fn granted_step_triggers(&mut self, patterns: StepPatterns) {
        let mut fired_granted = Vec::new();
        for gt in &self.granted_triggers {
            if let Some(g) = self.battlefield.find(gt.target) {
                let ctrl = self.effective_controller(g);
                let cid = match &g.state.kind {
                    ObjectKind::Card(id) => Some(id.clone()),
                    _ => None,
                };
                if let Trigger::Phase {
                    step: p_step,
                    whose,
                } = &gt.ability.trigger
                {
                    if patterns.matches(*p_step)
                        && self.matches_player_filter(whose, ctrl, self.active_player)
                    {
                        fired_granted.push((gt.target, cid, gt.ability.clone(), ctrl, gt.granter));
                    }
                }
            }
        }
        for (target, cid, ability, ctrl, granter) in fired_granted {
            self.try_add_pending_trigger(
                target,
                cid,
                1000,
                ability,
                ctrl,
                TriggerContext::default(),
                Qty::ONE,
                granter,
                None,
            );
        }
    }

    fn delayed_trigger_context(&self, dt: &DelayedTrigger) -> TriggerContext {
        let mut ctx = TriggerContext::default();
        if let Some(snapshot) = &dt.object
            && (snapshot.zone == ZoneId::Stack
                || self.battlefield.find(snapshot.old_group_id).is_some())
        {
            ctx.triggering_object = Some(snapshot.clone());
        }
        ctx
    }

    fn collect_event_triggers(
        &mut self,
        event: &GameEvent,
        left: &[(GroupId, Qty)],
        late: &[(GroupId, Qty)],
        absent: &[GroupId],
        once: &mut HashSet<OnceKey>,
    ) {
        self.battlefield_event_triggers(event, absent, once);
        self.off_battlefield_event_triggers(event, late, once);
        self.left_battlefield_event_triggers(event, left, once);
        self.delayed_event_triggers(event);
    }

    fn graveyard_arrivals(&self, events: &[GameEvent]) -> Vec<GraveyardArrival> {
        events
            .iter()
            .enumerate()
            .filter_map(|(at, event)| {
                let GameEventKind::ZoneChange {
                    object,
                    from,
                    to: ZoneId::Graveyard(_),
                } = &event.kind
                else {
                    return None;
                };
                let (_, card) = self.lki.moved_to(*object)?;
                Some(GraveyardArrival {
                    card,
                    qty: event.qty.clone(),
                    at,
                    from_battlefield: *from == ZoneId::Battlefield,
                })
            })
            .collect()
    }

    fn battlefield_event_triggers(
        &mut self,
        event: &GameEvent,
        absent: &[GroupId],
        once: &mut HashSet<OnceKey>,
    ) {
        let mut limited: Vec<(GroupId, usize, Qty)> = Vec::new();
        for g_idx in 0..self.battlefield.groups.len() {
            if absent.contains(&self.battlefield.groups[g_idx].id) {
                continue;
            }
            let (gid, ctrl, card_id, state, qty) = {
                let g = &self.battlefield.groups[g_idx];
                let cid = match &g.state.kind {
                    ObjectKind::Card(id) => Some(id.clone()),
                    _ => None,
                };
                let ctrl = match &event.kind {
                    GameEventKind::ControlLost { object, from, .. } if *object == g.id => *from,
                    _ => self.effective_controller(g),
                };
                (g.id, ctrl, cid, self.state_in_play(g), g.qty.clone())
            };

            for trigger in self.battlefield_triggered_abilities(g_idx) {
                if trigger.times_paid == Some(0) {
                    continue;
                }
                let (ab_idx, ta) = (trigger.index, &trigger.ability);
                let (granter, copy_link) = (trigger.granter, trigger.copy_link);

                if let Some((ctx, trigger_qty)) =
                    self.pile_event_triggers(ta, gid, &qty, ctrl, &state, event)
                    && once_key(ta, gid, ab_idx, event).is_none_or(|key| once.insert(key))
                {
                    let extra = self.additional_trigger_times(
                        self.battlefield.groups.get(g_idx),
                        &state,
                        event,
                    );
                    if ta.limit.is_some_and(|l| l.is_once_each_turn()) {
                        limited.push((gid, ab_idx, trigger_qty.clone()));
                    }
                    let trigger_qty = &trigger_qty
                        * &Qty::from(i64::from(1 + extra))
                        * Qty::from(i64::from(trigger.copies));

                    self.try_add_pending_trigger(
                        gid,
                        card_id.clone(),
                        ab_idx,
                        ta.clone(),
                        ctrl,
                        ctx,
                        trigger_qty,
                        granter,
                        copy_link,
                    );
                    if let Some((times, added)) =
                        trigger.times_paid.zip(self.pending_triggers.last_mut())
                        && added.source_group_id == gid
                        && added.ability_index == ab_idx
                    {
                        added.x_value = Some(Qty::from(times));
                    }
                }
            }
        }
        for (source, ability_index, qty) in limited {
            self.note_triggered(source, ability_index, &qty);
        }
    }

    fn off_battlefield_event_triggers(
        &mut self,
        event: &GameEvent,
        late: &[(GroupId, Qty)],
        once: &mut HashSet<OnceKey>,
    ) {
        for mut src in self.off_battlefield_trigger_sources() {
            for (_, arrived) in late.iter().filter(|(id, _)| *id == src.gid) {
                src.qty = src.qty.checked_sub(arrived).unwrap_or(Qty::ZERO);
            }
            if src.qty.is_zero() {
                continue;
            }
            let mut instances: Vec<mtg_ir::KeywordId> = Vec::new();
            for ab in &src.abilities {
                let times = ab.paid_for.map(|keyword| {
                    let instance = instances.iter().filter(|kind| **kind == keyword).count();
                    instances.push(keyword);
                    crate::keywords::replicate::times_paid(&src.state, keyword, instance)
                });
                if times == Some(0) {
                    continue;
                }
                let ab_idx = ab.face_ability_index;
                let ta = &ab.ability;
                if src.zone == ZoneId::Stack
                    && !matches!(&event.kind, GameEventKind::SpellCast { spell, .. } if *spell == src.gid)
                {
                    continue;
                }
                if let Some((ctx, trigger_qty)) = self.pile_event_triggers(
                    ta,
                    src.gid,
                    &src.qty,
                    src.controller,
                    &src.state,
                    event,
                ) && once_key(ta, src.gid, ab_idx, event).is_none_or(|key| once.insert(key))
                {
                    self.try_add_pending_trigger(
                        src.gid,
                        src.card_id.clone(),
                        ab_idx,
                        ta.clone(),
                        src.controller,
                        ctx,
                        trigger_qty,
                        None,
                        None,
                    );
                    if let Some((times, trigger)) = times.zip(self.pending_triggers.last_mut()) {
                        trigger.x_value = Some(Qty::from(times));
                    }
                }
            }
        }
    }

    /// Leaves-the-battlefield abilities look back at the objects as they last existed on the
    /// battlefield (rule 603.10a).
    fn left_battlefield_event_triggers(
        &mut self,
        event: &GameEvent,
        left: &[(GroupId, Qty)],
        once: &mut HashSet<OnceKey>,
    ) {
        let lki_object = match &event.kind {
            GameEventKind::ZoneChange { object, from, .. } if *from == ZoneId::Battlefield => {
                Some(*object)
            }
            GameEventKind::Death { object } => Some(*object),
            GameEventKind::KeywordDone { object, .. } | GameEventKind::Sacrificed { object }
                if self.battlefield.find(*object).is_none() =>
            {
                Some(*object)
            }
            _ => None,
        };
        let mut lki_sources: Vec<(GroupId, Qty)> = left.to_vec();
        if let Some(object) = lki_object
            && !lki_sources.iter().any(|(id, _)| *id == object)
        {
            lki_sources.push((object, event.qty.clone()));
        }
        if lki_object.is_some() {
            for (object, pile) in lki_sources {
                let Some(snapshot) = self.lki.get(object).cloned() else {
                    continue;
                };
                let ctrl = snapshot.state.controller.0;
                let cid = match &snapshot.state.kind {
                    ObjectKind::Card(id) => Some(id.clone()),
                    _ => None,
                };
                if self.has_card_def(&snapshot.state.kind) {
                    let lki_abilities = match &snapshot.types {
                        Some(types) => types.triggers.clone(),
                        None => self.triggers_without_recorded_types(object, &snapshot.state),
                    };
                    for (ab_idx, entry) in &lki_abilities {
                        let ab_idx = *ab_idx;
                        for ta in triggered_abilities(&entry.ability)
                            .filter(|ta| crate::zone_abilities::functions_on_battlefield(ta))
                        {
                            let ta = ta.as_ref();

                            if let Some((ctx, trigger_qty)) = self.pile_event_triggers(
                                ta,
                                snapshot.old_group_id,
                                &pile,
                                ctrl,
                                &snapshot.state,
                                event,
                            ) && ta.intervening_if.as_ref().is_none_or(|cond| {
                                let source = Some(snapshot.old_group_id);
                                self.evaluate_condition_from(cond, ctrl, source, &ctx)
                            }) && once_key(ta, snapshot.old_group_id, ab_idx, event)
                                .is_none_or(|key| once.insert(key))
                            {
                                let extra =
                                    self.additional_trigger_times(None, &snapshot.state, event);
                                let trigger_qty = &trigger_qty
                                    * &Qty::from(i64::from(1 + extra))
                                    * Qty::from(i64::from(entry.copies));

                                let pt = PendingTrigger {
                                    source_group_id: snapshot.old_group_id,
                                    source_card_id: cid.clone(),
                                    source_snapshot: Some(Box::new(snapshot.clone())),
                                    ability_index: ab_idx,
                                    ability: ta.clone(),
                                    controller: ctrl,
                                    trigger_context: ctx,
                                    qty: trigger_qty,
                                    ordered: false,
                                    x_value: None,
                                    granter: self.trigger_granter(ta, entry.granter),
                                    copy_link: entry.copy_link,
                                };
                                if !self.players[ctrl].lost {
                                    self.pending_triggers.push(pt);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn triggers_without_recorded_types(
        &self,
        object: GroupId,
        state: &ObjectState,
    ) -> Vec<(usize, crate::continuous::ComputedAbility)> {
        let Some(def) = self.get_card_def(&state.kind) else {
            return Vec::new();
        };
        let mut lki_abilities: Vec<crate::continuous::ComputedAbility> =
            if state.applied_effects.is_empty() {
                let token_granter = match &state.kind {
                    ObjectKind::Token(token) => token.granter,
                    _ => None,
                };
                def.active_face(state)
                    .abilities
                    .iter()
                    .cloned()
                    .map(|ab| crate::continuous::ComputedAbility::new(ab, token_granter))
                    .collect()
            } else {
                let group = Group::new(object, Qty::ONE, state.clone());
                self.compute_characteristics(&group).abilities.clone()
            };
        if !state.face_down && state.applied_effects.is_empty() {
            for part in &state.merged {
                if part.face_down {
                    continue;
                }
                if let Some(part_def) = self.get_card_def(&part.kind) {
                    let mut part_state = state.clone();
                    part_state.current_face = part.current_face;
                    lki_abilities.extend(
                        part_def
                            .active_face(&part_state)
                            .abilities
                            .iter()
                            .cloned()
                            .map(|ab| crate::continuous::ComputedAbility::new(ab, None)),
                    );
                }
            }
        }
        lki_abilities.into_iter().enumerate().collect()
    }

    fn delayed_event_triggers(&mut self, event: &GameEvent) {
        let mut fired_delayed = Vec::new();
        for (idx, dt) in self.delayed_triggers.iter().enumerate() {
            if self.players[dt.controller].lost {
                continue;
            }
            let dummy_state = ObjectState::new_token(
                crate::catalog::TokenDef::new("Delayed", vec![], None, None),
                PlayerId(dt.controller),
            );
            if let Some(ctx) = self.matches_event_trigger(
                &dt.ability,
                dt.source,
                dt.controller,
                &dummy_state,
                event,
            ) {
                fired_delayed.push((idx, ctx, dt.clone()));
            }
        }

        for (idx, ctx, dt) in fired_delayed.into_iter().rev() {
            if dt.one_shot {
                self.delayed_triggers.remove(idx);
            }
            self.try_add_pending_trigger(
                dt.source,
                None,
                0,
                dt.ability,
                dt.controller,
                ctx,
                Qty::ONE,
                None,
                None,
            );
            if let Some(pt) = self.pending_triggers.last_mut() {
                pt.x_value = dt.x_value;
                pt.granter = dt.granter;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn try_add_pending_trigger(
        &mut self,
        source_group_id: GroupId,
        source_card_id: Option<String>,
        ability_index: usize,
        ability: TriggeredAbility,
        controller: usize,
        trigger_context: TriggerContext,
        qty: Qty,
        granter: Option<crate::granter::Granter>,
        copy_link: Option<u64>,
    ) {
        if let Some(ref cond) = ability.intervening_if {
            if !self.evaluate_condition_from(
                cond,
                controller,
                Some(source_group_id),
                &trigger_context,
            ) {
                return;
            }
        }

        if ability.limit.is_some_and(|l| l.is_once_each_turn()) {
            if let Some(g) = self.battlefield.find(source_group_id) {
                let times = g
                    .state
                    .triggers_this_turn
                    .get(&ability_index)
                    .copied()
                    .unwrap_or(0);
                if times > 0 {
                    return;
                }
            }
        }

        if self.players[controller].lost {
            return;
        }

        if let Some(existing) = self.pending_triggers.iter_mut().find(|pt| {
            pt.source_group_id == source_group_id
                && pt.ability_index == ability_index
                && pt.ability == ability
                && pt.controller == controller
                && pt.granter == granter
                && pt.copy_link == copy_link
                && same_event_for(&ability, &pt.trigger_context, &trigger_context)
        }) {
            existing.qty += qty;
        } else {
            let zone = self.zone_of(source_group_id).unwrap_or(ZoneId::Battlefield);
            let source_snapshot = self.snapshot_object(source_group_id, zone).map(Box::new);
            self.pending_triggers.push(PendingTrigger {
                source_group_id,
                source_card_id,
                source_snapshot,
                ability_index,
                ability,
                controller,
                trigger_context,
                qty,
                ordered: false,
                x_value: None,
                granter,
                copy_link,
            });
        }
    }

    pub(crate) fn matches_event_trigger(
        &self,
        ta: &TriggeredAbility,
        source: impl Into<FilterSource>,
        source_controller: usize,
        source_state: &ObjectState,
        event: &GameEvent,
    ) -> Option<TriggerContext> {
        let Trigger::Event {
            event: ref pattern, ..
        } = ta.trigger
        else {
            return None;
        };
        if let GameEventKind::DoorUnlocked { door, .. } = &event.kind
            && matches!(pattern, EventPattern::UnlocksDoor { fully: false })
        {
            let on_half = self.get_card_def(&source_state.kind).is_some_and(|def| {
                def.faces.get(door.face()).is_some_and(|f| {
                    f.abilities
                        .iter()
                        .any(|a| matches!(a, mtg_ir::Ability::Triggered(t) if t == ta))
                })
            });
            if !on_half {
                return None;
            }
        }
        self.matches_event_pattern(
            pattern,
            source.into(),
            source_controller,
            Some(source_state),
            event,
        )
    }

    fn object_matches_event_filter(
        &self,
        object: GroupId,
        filter: &Filter,
        source: FilterSource,
        source_controller: usize,
    ) -> bool {
        if matches!(filter, Filter::SelfRef) {
            source == FilterSource::Object(object)
        } else if let Some(g) = self.battlefield.find(object) {
            self.matches_static_ability_filter(g, filter, source, source_controller)
        } else {
            true
        }
    }

    fn matches_event_pattern(
        &self,
        pattern: &EventPattern,
        source: FilterSource,
        source_controller: usize,
        source_state: Option<&ObjectState>,
        event: &GameEvent,
    ) -> Option<TriggerContext> {
        match pattern {
            EventPattern::ZoneChange { filter, from, to } => {
                let GameEventKind::ZoneChange {
                    object,
                    from: ev_from,
                    to: ev_to,
                } = &event.kind
                else {
                    return None;
                };

                if let Some(f) = from {
                    if ev_from.kind() != *f {
                        return None;
                    }
                }
                if let Some(t) = to {
                    if ev_to.kind() != *t {
                        return None;
                    }
                }

                let snapshot = if *ev_from == ZoneId::Battlefield {
                    self.lki.get(*object).cloned()
                } else {
                    let landed = self
                        .lki
                        .moved_to(*object)
                        .filter(|(zone, _)| zone == ev_to)
                        .map(|(_, group)| group)
                        .unwrap_or(*object);
                    self.snapshot_object(landed, *ev_to)
                };

                let snap = snapshot?;

                if !self.snapshot_matches_filter(&snap, filter, source, source_controller) {
                    return None;
                }

                Some(TriggerContext {
                    triggering_object: Some(Box::new(snap.clone())),
                    triggering_player: Some(snap.state.controller.0),
                    amount: Some(event.qty.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::Dies { filter } => {
                let object = match &event.kind {
                    GameEventKind::Death { object } => *object,
                    GameEventKind::ZoneChange {
                        object,
                        from: ZoneId::Battlefield,
                        to: ZoneId::Graveyard(_),
                    } => *object,
                    _ => return None,
                };

                let snap = self.lki.get(object)?;
                if !self.snapshot_matches_filter(snap, filter, source, source_controller) {
                    return None;
                }

                Some(TriggerContext {
                    triggering_object: Some(Box::new(snap.clone())),
                    triggering_player: Some(snap.state.controller.0),
                    amount: Some(event.qty.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::SpellCast {
                filter,
                caster,
                order,
                from_zone,
            } => {
                let (spell, card_id, ev_caster, ev_from) = match &event.kind {
                    GameEventKind::SpellCast {
                        spell,
                        card_id,
                        caster,
                        from_zone,
                    } => (*spell, card_id, *caster, *from_zone),
                    _ => return None,
                };

                if !self.matches_player_filter(caster, source_controller, ev_caster) {
                    return None;
                }

                if let Some(ord) = order {
                    if self.players[ev_caster].spells_cast_this_turn != *ord as usize {
                        return None;
                    }
                }

                if let Some(fz) = from_zone {
                    if ev_from.map(|z| z.kind()) != Some(*fz) {
                        return None;
                    }
                }

                if let Some(run) = self.stack.find(spell) {
                    if !self.state_matches_filter(
                        &run.state,
                        filter,
                        Some(source.group()),
                        source_controller,
                    ) {
                        return None;
                    }
                } else if let Some(cid) = card_id {
                    let dummy_state = ObjectState::new_card(cid.clone(), PlayerId(ev_caster));
                    if !self.state_matches_filter(
                        &dummy_state,
                        filter,
                        Some(source.group()),
                        source_controller,
                    ) {
                        return None;
                    }
                }

                Some(TriggerContext {
                    triggering_object: self.snapshot_object(spell, ZoneId::Stack).map(Box::new),
                    triggering_player: Some(ev_caster),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::SpellCopied { filter } => {
                let GameEventKind::SpellCopied { spell } = &event.kind else {
                    return None;
                };
                if let Some(run) = self.stack.find(*spell) {
                    if !self.state_matches_filter(
                        &run.state,
                        filter,
                        Some(source.group()),
                        source_controller,
                    ) {
                        return None;
                    }
                }
                Some(TriggerContext {
                    triggering_object: self.snapshot_object(*spell, ZoneId::Stack).map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::TappedForMana { filter, player } => {
                let GameEventKind::TappedForMana {
                    object,
                    player: tapper,
                } = &event.kind
                else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *tapper) {
                    return None;
                }
                let g = self.battlefield.find(*object)?;
                if !self.matches_static_ability_filter(g, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: Some(*tapper),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::AbilityActivated { filter, not_mana } => {
                let GameEventKind::AbilityActivated {
                    source: act_source,
                    is_mana,
                    ..
                } = &event.kind
                else {
                    return None;
                };
                if *not_mana && *is_mana {
                    return None;
                }
                if let Some(g) = self.battlefield.find(*act_source) {
                    if !self.matches_static_ability_filter(g, filter, source, source_controller) {
                        return None;
                    }
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*act_source, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::KeywordActivated {
                player,
                keyword,
                of,
            } => {
                let GameEventKind::AbilityActivated {
                    source: activated_of,
                    player: activator,
                    keyword: Some(activated),
                    ..
                } = &event.kind
                else {
                    return None;
                };
                let matches = activated.is_a(*keyword)
                    && of.as_ref().is_none_or(|of| {
                        self.battlefield.find(*activated_of).is_some_and(|g| {
                            self.matches_static_ability_filter(g, of, source, source_controller)
                        })
                    })
                    && self.matches_player_filter(player, source_controller, *activator);
                matches.then_some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*activator),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Attacks { filter, alone } => {
                let GameEventKind::Attacks {
                    attacker,
                    defender_seat,
                } = &event.kind
                else {
                    return None;
                };
                let attackers = self
                    .attacks
                    .iter()
                    .fold(Qty::ZERO, |sum, attack| &sum + &attack.qty);
                if *alone && attackers != Qty::ONE {
                    return None;
                }
                if let Some(g) = self.battlefield.find(*attacker) {
                    if !self.matches_static_ability_filter(g, filter, source, source_controller) {
                        return None;
                    }
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*attacker, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: Some(*defender_seat),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::AttacksWith {
                filter,
                others,
                count,
            } => self.attacks_with_others(
                &event.kind,
                (filter, others, *count),
                source,
                source_controller,
            ),
            EventPattern::AttacksTarget { attacker, target } => {
                let GameEventKind::Attacks {
                    attacker: att,
                    defender_seat,
                } = &event.kind
                else {
                    return None;
                };
                if let Some(g) = self.battlefield.find(*att) {
                    if !self.matches_static_ability_filter(g, attacker, source, source_controller) {
                        return None;
                    }
                }
                match target {
                    AttackTargetFilter::Any => {}
                    AttackTargetFilter::Player(pf) => {
                        if !self.matches_player_filter(pf, source_controller, *defender_seat) {
                            return None;
                        }
                    }
                    AttackTargetFilter::PlayerWithMostLife => {
                        if !self.attacks_player_with_most_life(*att) {
                            return None;
                        }
                    }
                    AttackTargetFilter::Planeswalker | AttackTargetFilter::Battle => return None,
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*att, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: Some(*defender_seat),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Blocks { blocker, attacker } => {
                let GameEventKind::Blocks {
                    blocker: blk,
                    attacker: att,
                    first,
                } = &event.kind
                else {
                    return None;
                };
                if attacker.is_none() && !first {
                    return None;
                }
                if let Some(g) = self.battlefield.find(*blk) {
                    if !self.matches_static_ability_filter(g, blocker, source, source_controller) {
                        return None;
                    }
                }
                if let Some(att_filter) = attacker {
                    if let Some(g) = self.battlefield.find(*att) {
                        if !self.matches_static_ability_filter(
                            g,
                            att_filter,
                            source,
                            source_controller,
                        ) {
                            return None;
                        }
                    }
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*blk, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::DealsDamage {
                source: src_filter,
                target,
                combat_only,
            } => {
                let (src, tgt, amt, is_combat) = match &event.kind {
                    GameEventKind::Damage {
                        source,
                        target,
                        amount,
                        ..
                    } => (*source, *target, amount.clone(), false),
                    GameEventKind::CombatDamage(cde) => {
                        let target_choice = match cde.target {
                            crate::combat::CombatDamageTarget::Group(g) => TargetChoice::Object(g),
                            crate::combat::CombatDamageTarget::Player(p) => {
                                TargetChoice::Player(PlayerId(p))
                            }
                        };
                        (cde.source, target_choice, cde.amount.clone(), true)
                    }
                    _ => return None,
                };

                if *combat_only && !is_combat {
                    return None;
                }

                if !self.object_matches_event_filter(src, src_filter, source, source_controller) {
                    return None;
                }

                let (damaged_snap, triggering_p) = match tgt {
                    TargetChoice::Skipped => return None,
                    TargetChoice::Object(gid) => {
                        let snap = self.snapshot_object(gid, ZoneId::Battlefield);
                        match target {
                            DamageTargetFilter::Any => (snap.map(Box::new), None),
                            DamageTargetFilter::Creature(maybe_f) => {
                                let s = snap.as_ref()?;
                                if !self.snapshot_has_type(s, CardType::Creature) {
                                    return None;
                                }
                                if let Some(f) = maybe_f {
                                    if !self.snapshot_matches_filter(
                                        s,
                                        f,
                                        source,
                                        source_controller,
                                    ) {
                                        return None;
                                    }
                                }
                                (snap.map(Box::new), None)
                            }
                            DamageTargetFilter::Planeswalker
                            | DamageTargetFilter::PlayerOrPlaneswalker => {
                                let s = snap.as_ref()?;
                                if !self.snapshot_has_type(s, CardType::Planeswalker) {
                                    return None;
                                }
                                (snap.map(Box::new), None)
                            }
                            DamageTargetFilter::Player(_) | DamageTargetFilter::Battle => {
                                return None;
                            }
                        }
                    }
                    TargetChoice::Player(p) => match target {
                        DamageTargetFilter::Any | DamageTargetFilter::PlayerOrPlaneswalker => {
                            (None, Some(p.0))
                        }
                        DamageTargetFilter::Player(pf) => {
                            if !self.matches_player_filter(pf, source_controller, p.0) {
                                return None;
                            }
                            (None, Some(p.0))
                        }
                        DamageTargetFilter::Creature(_)
                        | DamageTargetFilter::Planeswalker
                        | DamageTargetFilter::Battle => return None,
                    },
                };

                Some(TriggerContext {
                    triggering_object: self.snapshot_object(src, ZoneId::Battlefield).map(Box::new),
                    triggering_player: triggering_p,
                    amount: Some(amt),
                    damaged_object: damaged_snap,
                })
            }
            EventPattern::DealtDamage {
                target,
                combat_only,
                excess_only,
            } => {
                let (tgt, amt, excess, is_combat) = match &event.kind {
                    GameEventKind::Damage {
                        target,
                        amount,
                        excess,
                        ..
                    } => (*target, amount.clone(), excess, false),
                    GameEventKind::TookCombatDamage {
                        object,
                        amount,
                        excess,
                    } => (TargetChoice::Object(*object), amount.clone(), excess, true),
                    _ => return None,
                };
                if (*combat_only && !is_combat) || (*excess_only && !excess.is_positive()) {
                    return None;
                }
                match tgt {
                    TargetChoice::Object(gid) => {
                        if !self.object_matches_event_filter(gid, target, source, source_controller)
                        {
                            return None;
                        }
                        Some(TriggerContext {
                            triggering_object: self
                                .snapshot_object(gid, ZoneId::Battlefield)
                                .map(Box::new),
                            triggering_player: None,
                            amount: Some(amt),
                            damaged_object: None,
                        })
                    }
                    _ => None,
                }
            }
            EventPattern::DamagePrevented { target } => {
                let GameEventKind::DamagePrevented {
                    target: hit,
                    amount,
                    ..
                } = &event.kind
                else {
                    return None;
                };
                let matches_target = match (target, hit) {
                    (DamageTargetFilter::Any, _) => true,
                    (DamageTargetFilter::Player(pf), TargetChoice::Player(p)) => {
                        self.matches_player_filter(pf, source_controller, p.0)
                    }
                    (DamageTargetFilter::PlayerOrPlaneswalker, TargetChoice::Player(_)) => true,
                    (DamageTargetFilter::Creature(_), TargetChoice::Object(_)) => true,
                    _ => false,
                };
                if !matches_target {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: match hit {
                        TargetChoice::Player(p) => Some(p.0),
                        TargetChoice::Object(_) | TargetChoice::Skipped => None,
                    },
                    amount: Some(amount.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::LifeGained { player } => {
                let GameEventKind::LifeChange { player: p, delta } = &event.kind else {
                    return None;
                };
                if *delta <= 0 {
                    return None;
                }
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(Qty::Small(*delta)),
                    damaged_object: None,
                })
            }
            EventPattern::LifeLost { player } => {
                let GameEventKind::LifeChange { player: p, delta } = &event.kind else {
                    return None;
                };
                if *delta >= 0 {
                    return None;
                }
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(Qty::Small(-delta)),
                    damaged_object: None,
                })
            }
            EventPattern::DrawCard { player, order } => {
                let GameEventKind::DrawCard { player: p } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                if let Some(ord) = order {
                    if self.players[*p].cards_drawn_this_turn != *ord as usize {
                        return None;
                    }
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(event.qty.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::Discards { player, filter } => {
                let GameEventKind::Discard { player: p, card } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                let discarded = card.and_then(|gid| self.snapshot_card(gid));
                if let Some(filter) = filter
                    && !discarded.as_ref().is_some_and(|card| {
                        self.snapshot_matches_filter(card, filter, source, source_controller)
                    })
                {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: discarded.map(Box::new),
                    triggering_player: Some(*p),
                    amount: Some(event.qty.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::BecomesTapped { filter } => {
                let GameEventKind::BecomesTapped { object } = &event.kind else {
                    return None;
                };
                if !self.object_matches_event_filter(*object, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::BecomesUntapped { filter }
            | EventPattern::PhasesOut { filter }
            | EventPattern::PhasesIn { filter } => {
                let object = match (pattern, &event.kind) {
                    (
                        EventPattern::BecomesUntapped { .. },
                        GameEventKind::BecomesUntapped { object },
                    )
                    | (EventPattern::PhasesOut { .. }, GameEventKind::PhasesOut { object })
                    | (EventPattern::PhasesIn { .. }, GameEventKind::PhasesIn { object }) => object,
                    _ => return None,
                };
                if !self.object_matches_event_filter(*object, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::CounterAdded {
                filter,
                counter,
                nth,
            } => {
                let GameEventKind::Counters {
                    object,
                    counter: c,
                    count,
                } = &event.kind
                else {
                    return None;
                };
                if let Some(want_c) = counter {
                    if c != want_c {
                        return None;
                    }
                }
                if let Some(n) = nth {
                    let now = self
                        .battlefield
                        .find(*object)
                        .and_then(|g| g.state.counters.get(c).cloned())
                        .unwrap_or(crate::qty::Qty::ZERO);
                    let before = &now - count;
                    let n = crate::qty::Qty::from(i64::from(*n));
                    if before >= n || now < n {
                        return None;
                    }
                }
                if !self.object_matches_event_filter(*object, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(count.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::CounterRemoved {
                filter,
                counter,
                last,
                in_exile,
            } => {
                let GameEventKind::CountersRemoved {
                    object,
                    counter: c,
                    count,
                } = &event.kind
                else {
                    return None;
                };
                if let Some(want_c) = counter {
                    if c != want_c {
                        return None;
                    }
                }
                if *in_exile && self.exile.find(*object).is_none() {
                    return None;
                }
                if *last && self.counters_on(*object, *c).is_positive() {
                    return None;
                }
                if !self.object_matches_event_filter(*object, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(
                            *object,
                            self.zone_of(*object).unwrap_or(ZoneId::Battlefield),
                        )
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(count.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::TokenCreated { filter, player } => {
                let (obj, p) = match &event.kind {
                    GameEventKind::TokenCreated { object, player } => (*object, *player),
                    _ => return None,
                };
                if !self.matches_player_filter(player, source_controller, p) {
                    return None;
                }
                if let Some(g) = self.battlefield.find(obj) {
                    if !self.matches_static_ability_filter(g, filter, source, source_controller) {
                        return None;
                    }
                }
                Some(TriggerContext {
                    triggering_object: self.snapshot_object(obj, ZoneId::Battlefield).map(Box::new),
                    triggering_player: Some(p),
                    amount: Some(event.qty.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::Sacrificed { filter } => {
                let GameEventKind::Sacrificed { object } = &event.kind else {
                    return None;
                };
                let snap = if let Some(s) = self.lki.get(*object) {
                    s.clone()
                } else if let Some(s) = self.snapshot_object(*object, ZoneId::Battlefield) {
                    s
                } else {
                    return None;
                };
                if !self.snapshot_matches_filter(&snap, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: Some(Box::new(snap.clone())),
                    triggering_player: Some(snap.state.controller.0),
                    amount: Some(event.qty.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::LandPlayed { player } => {
                let GameEventKind::LandPlayed { player: p, land } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*land, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: Some(*p),
                    amount: Some(event.qty.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::BecomesTarget { target, targeter } => {
                let GameEventKind::BecomesTarget {
                    target: tgt,
                    targeter: trg,
                } = &event.kind
                else {
                    return None;
                };
                if !self.object_matches_event_filter(*tgt, target, source, source_controller) {
                    return None;
                }
                if let Some(trg_filter) = targeter {
                    if let Some(trg_id) = trg {
                        if let Some(g) = self
                            .battlefield
                            .find(*trg_id)
                            .or_else(|| self.stack.find(*trg_id))
                        {
                            if !self.matches_static_ability_filter(
                                g,
                                trg_filter,
                                source,
                                source_controller,
                            ) {
                                return None;
                            }
                        }
                    } else {
                        return None;
                    }
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*tgt, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::AttackDeclared { attacker, defender } => {
                let GameEventKind::AttackDeclared {
                    attacking_player,
                    defender: attacked,
                } = &event.kind
                else {
                    return None;
                };
                if !self.matches_player_filter(attacker, source_controller, *attacking_player) {
                    return None;
                }
                match (defender, attacked) {
                    (None, None) => {}
                    (Some(pf), Some(seat)) => {
                        if !self.matches_player_filter(pf, source_controller, *seat) {
                            return None;
                        }
                    }
                    _ => return None,
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(attacked.unwrap_or(*attacking_player)),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Unblocked { attacker } => {
                let GameEventKind::Unblocked { attacker: att } = &event.kind else {
                    return None;
                };
                if !self.object_matches_event_filter(*att, attacker, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*att, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::CounterSpell { target } => {
                let GameEventKind::CounterSpell { spell } = &event.kind else {
                    return None;
                };
                if let Some(g) = self.stack.find(*spell) {
                    if !self.matches_static_ability_filter(g, target, source, source_controller) {
                        return None;
                    }
                }
                Some(TriggerContext {
                    triggering_object: self.snapshot_object(*spell, ZoneId::Stack).map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::SearchesLibrary { player } => {
                let GameEventKind::SearchesLibrary { player: p } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Shuffles { player } => {
                let GameEventKind::Shuffles { player: p } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::LosesGame { player } => {
                let GameEventKind::LosesGame { player: p } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Transforms { filter, into } => {
                let GameEventKind::Transforms { object } = &event.kind else {
                    return None;
                };
                if !std::iter::once(filter).chain(into).all(|wanted| {
                    self.object_matches_event_filter(*object, wanted, source, source_controller)
                }) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::ClassLevelUp { level } => {
                let GameEventKind::ClassLevelUp {
                    object,
                    level: reached,
                } = &event.kind
                else {
                    return None;
                };
                if source != FilterSource::Object(*object) || level.is_some_and(|n| n != *reached) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: Some(source_controller),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::UnlocksDoor { fully } => {
                let object = match (&event.kind, fully) {
                    (GameEventKind::DoorUnlocked { object, .. }, false) => *object,
                    (GameEventKind::FullyUnlocked { object }, true) => *object,
                    _ => return None,
                };
                if source != FilterSource::Object(object) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: Some(source_controller),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Mutates { filter } => {
                let GameEventKind::Mutated { object } = &event.kind else {
                    return None;
                };
                if !self.object_matches_event_filter(*object, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::TurnedFaceUp { filter } => {
                let GameEventKind::TurnedFaceUp { object } = &event.kind else {
                    return None;
                };
                if !self.object_matches_event_filter(*object, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Attached { attachment, target } => {
                let GameEventKind::Attached {
                    attachment: att,
                    target: tgt,
                } = &event.kind
                else {
                    return None;
                };
                if !self.object_matches_event_filter(*att, attachment, source, source_controller) {
                    return None;
                }
                if let Some(tgt_f) = target {
                    if let Some(tgt_id) = tgt {
                        if let Some(g) = self.battlefield.find(*tgt_id) {
                            if !self.matches_static_ability_filter(
                                g,
                                tgt_f,
                                source,
                                source_controller,
                            ) {
                                return None;
                            }
                        }
                    } else {
                        return None;
                    }
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*att, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Unattached { attachment } => {
                let (att, host) = match &event.kind {
                    GameEventKind::Unattached { attachment, from } => (attachment, *from),
                    GameEventKind::ZoneChange {
                        object,
                        from: ZoneId::Battlefield,
                        ..
                    } => (object, self.lki.get(*object)?.state.attached_to?),
                    _ => return None,
                };
                if !self.object_matches_event_filter(*att, attachment, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(host, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::ControlLost { filter } => {
                let GameEventKind::ControlLost { object, from, .. } = &event.kind else {
                    return None;
                };
                if *from != source_controller {
                    return None;
                }
                if !self.object_matches_event_filter(*object, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::SagaChapter { saga, chapter } => {
                let GameEventKind::SagaChapter {
                    saga: s,
                    chapter: ch,
                } = &event.kind
                else {
                    return None;
                };
                if let Some(want_ch) = chapter {
                    if *ch != Some(*want_ch) {
                        return None;
                    }
                }
                if !self.object_matches_event_filter(*s, saga, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self.snapshot_object(*s, ZoneId::Battlefield).map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::BattleDefeated { filter } => {
                let GameEventKind::BattleDefeated { battle } = &event.kind else {
                    return None;
                };
                if !self.object_matches_event_filter(*battle, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*battle, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::DayNightChanges => {
                matches!(event.kind, GameEventKind::DayNightChanges).then(TriggerContext::default)
            }
            EventPattern::Foretells { player } => {
                let GameEventKind::Foretells { player: who } = &event.kind else {
                    return None;
                };
                self.matches_player_filter(player, source_controller, *who)
                    .then(|| TriggerContext {
                        triggering_object: None,
                        triggering_player: Some(*who),
                        amount: Some(event.qty.clone()),
                        damaged_object: None,
                    })
            }
            EventPattern::Scry { player } => {
                let GameEventKind::Scry { player: p } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(event.qty.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::TakeInitiative { .. } => None,
            EventPattern::Surveil { player } => {
                let GameEventKind::Surveil { player: p } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(event.qty.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::Explore { filter } => {
                let GameEventKind::Explore { object } = &event.kind else {
                    return None;
                };
                if !self.object_matches_event_filter(*object, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Mentors { filter } => {
                let GameEventKind::Mentored { mentor, student } = &event.kind else {
                    return None;
                };
                if !self.object_matches_event_filter(*mentor, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*student, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Connive { filter } => {
                let GameEventKind::Connive { object, player } = &event.kind else {
                    return None;
                };
                if !self.object_matches_event_filter(*object, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: Some(*player),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Cycle { player, filter } => {
                let GameEventKind::Cycle { player: p, card, x } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                let cycled = self.snapshot_card(*card)?;
                if !self.snapshot_matches_filter(&cycled, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: Some(Box::new(cycled)),
                    triggering_player: Some(*p),
                    amount: Some(x.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::Crew { vehicle } => {
                let GameEventKind::BecomesCrewed {
                    vehicle: v,
                    creatures,
                } = &event.kind
                else {
                    return None;
                };
                if !self.object_matches_event_filter(*v, vehicle, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self.snapshot_object(*v, ZoneId::Battlefield).map(Box::new),
                    triggering_player: None,
                    amount: Some(creatures.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::Crews { creature, saddles } => {
                let GameEventKind::Crews {
                    creature: crewing,
                    vehicle,
                    saddles: saddling,
                } = &event.kind
                else {
                    return None;
                };
                if saddles != saddling
                    || !self.object_matches_event_filter(
                        *crewing,
                        creature,
                        source,
                        source_controller,
                    )
                {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*vehicle, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Equip { equipment } => {
                let GameEventKind::Equip { equipment: eq } = &event.kind else {
                    return None;
                };
                if !self.object_matches_event_filter(*eq, equipment, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self.snapshot_object(*eq, ZoneId::Battlefield).map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Fight { filter } => {
                let GameEventKind::Fight { object } = &event.kind else {
                    return None;
                };
                if !self.object_matches_event_filter(*object, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Proliferate { player } => {
                let GameEventKind::Proliferate { player: p } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::KeywordAction { action, player } => {
                let GameEventKind::KeywordAction {
                    action: done,
                    player: p,
                    object,
                } = &event.kind
                else {
                    return None;
                };
                if done != action || !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: object
                        .and_then(|id| self.snapshot_object(id, ZoneId::Battlefield))
                        .map(Box::new),
                    triggering_player: Some(*p),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Championed { filter } => {
                let GameEventKind::Championed { champion, object } = &event.kind else {
                    return None;
                };
                if source != FilterSource::Object(*champion)
                    || !self.object_matches_event_filter(*object, filter, source, source_controller)
                {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: Some(source_controller),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::BecomesMonstrous { filter } => {
                let GameEventKind::BecomesMonstrous { object, amount } = &event.kind else {
                    return None;
                };
                if !self.object_matches_event_filter(*object, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(amount.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::KeywordDone {
                keyword,
                filter,
                other,
            } => {
                let GameEventKind::KeywordDone {
                    keyword: done,
                    object,
                    other: acted_on,
                } = &event.kind
                else {
                    return None;
                };
                if done != keyword {
                    return None;
                }
                let known = |id: GroupId| {
                    self.snapshot_object(id, ZoneId::Battlefield)
                        .or_else(|| self.lki.get(id).cloned())
                };
                let actor = known(*object)?;
                if !self.snapshot_matches_filter(&actor, filter, source, source_controller) {
                    return None;
                }
                if let Some(wanted) = other {
                    let acted_on = known((*acted_on)?)?;
                    if !self.snapshot_matches_filter(&acted_on, wanted, source, source_controller) {
                        return None;
                    }
                }
                Some(TriggerContext {
                    triggering_player: Some(actor.state.controller.0),
                    triggering_object: Some(Box::new(actor)),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Exert {
                filter,
                as_it_attacks,
            } => {
                let GameEventKind::Exert {
                    object,
                    player,
                    attacking,
                } = &event.kind
                else {
                    return None;
                };
                if *player != source_controller || (*as_it_attacks && !attacking) {
                    return None;
                }
                if !self.object_matches_event_filter(*object, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*object, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: Some(*player),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::BecomesBlocked {
                attacker,
                blocker,
                count,
            } => {
                let GameEventKind::BecomesBlocked {
                    attacker: att,
                    blocker: blk,
                    blockers: blocker_total,
                } = &event.kind
                else {
                    return None;
                };
                if blocker.is_some() != blk.is_some() {
                    return None;
                }
                if let Some(c) = count {
                    let n = i64::from(*blocker_total);
                    if n < i64::from(c.min) || c.max.is_some_and(|m| n > i64::from(m)) {
                        return None;
                    }
                }
                if !self.object_matches_event_filter(*att, attacker, source, source_controller) {
                    return None;
                }
                if let (Some(blocker_filter), Some(blk)) = (blocker, blk) {
                    if let Some(g) = self.battlefield.find(*blk) {
                        if !self.matches_static_ability_filter(
                            g,
                            blocker_filter,
                            source,
                            source_controller,
                        ) {
                            return None;
                        }
                    }
                }
                let subject = blk.unwrap_or(*att);
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(subject, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::SpellResolved => {
                let GameEventKind::SpellResolved { controller, .. } = &event.kind else {
                    return None;
                };
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*controller),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::AnyOf(patterns) => patterns.iter().find_map(|p| {
                self.matches_event_pattern(p, source, source_controller, source_state, event)
            }),
            EventPattern::CommitsCrime { player } => {
                let GameEventKind::CommitsCrime { player: p } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Expends { player, amount } => {
                let GameEventKind::Expends {
                    player: p,
                    before,
                    after,
                } = &event.kind
                else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                let threshold = u64::from(*amount);
                if *before >= threshold || *after < threshold {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(Qty::from(i64::from(*amount))),
                    damaged_object: None,
                })
            }
            EventPattern::RollsToVisit { player, numbers } => {
                let GameEventKind::RollsToVisit { player: p, result } = &event.kind else {
                    return None;
                };
                match numbers {
                    mtg_ir::trigger::VisitNumbers::Any => {}
                    mtg_ir::trigger::VisitNumbers::CardLights => {
                        let lights = source_state
                            .map(|s| s.attraction_lights.as_slice())
                            .unwrap_or(&[]);
                        if !lights.contains(result) {
                            return None;
                        }
                    }
                    mtg_ir::trigger::VisitNumbers::Explicit(lit) => {
                        if !lit.contains(result) {
                            return None;
                        }
                    }
                }
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(Qty::from(i64::from(*result))),
                    damaged_object: None,
                })
            }
            EventPattern::FlipsCoin { player } => {
                let GameEventKind::FlipsCoin { player: p, .. } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: None,
                    damaged_object: None,
                })
            }
            EventPattern::WinsCoinFlip { player } => {
                let GameEventKind::FlipsCoin {
                    player: p,
                    won: Some(true),
                    ..
                } = &event.kind
                else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: None,
                    damaged_object: None,
                })
            }
            EventPattern::LosesCoinFlip { player } => {
                let GameEventKind::FlipsCoin {
                    player: p,
                    won: Some(false),
                    ..
                } = &event.kind
                else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: None,
                    damaged_object: None,
                })
            }
            EventPattern::RollsDie { player, result } => {
                let GameEventKind::RollsDie {
                    player: p,
                    result: r,
                    ..
                } = &event.kind
                else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                if let Some(wanted) = result
                    && *r != *wanted
                {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(Qty::from(i64::from(*r))),
                    damaged_object: None,
                })
            }
            EventPattern::FacesDilemma { player } => {
                let GameEventKind::FacesDilemma { player: p } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: None,
                    triggering_player: Some(*p),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::CardRevealed { filter, player } => {
                let GameEventKind::Reveal { player: p, card } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                let snap = self.snapshot_object(*card, ZoneId::Hand(*p))?;
                if !self.snapshot_matches_filter(&snap, filter, source, source_controller) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: Some(Box::new(snap)),
                    triggering_player: Some(*p),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
        }
    }

    pub fn matches_player_filter(
        &self,
        filter: &PlayerFilter,
        controller: usize,
        target_seat: usize,
    ) -> bool {
        match filter {
            PlayerFilter::You => target_seat == controller,
            PlayerFilter::Opponent => target_seat != controller,
            PlayerFilter::Any => true,
            PlayerFilter::Defending => target_seat != self.active_player,
            PlayerFilter::Triggering => true,
            PlayerFilter::ControllerOf(_obj_ref) => target_seat == controller,
            PlayerFilter::Enchanted => false,
        }
    }

    pub fn evaluate_condition(
        &self,
        cond: &Condition,
        controller: usize,
        ctx: &TriggerContext,
    ) -> bool {
        self.evaluate_condition_from(cond, controller, None, ctx)
    }

    fn matching_for_condition(
        &self,
        group: &Group,
        filter: &Filter,
        controller: usize,
        source: Option<GroupId>,
    ) -> Qty {
        self.matching_in_group(group, filter, source.unwrap_or(group.id), controller)
    }

    pub(crate) fn source_of_ability(&self, id: GroupId) -> GroupId {
        match self.stack.find(id).map(|g| &g.state.kind) {
            Some(ObjectKind::Ability(ability)) => ability
                .source_snapshot
                .as_ref()
                .map_or(ability.source_group_id, |snapshot| snapshot.old_group_id),
            _ => id,
        }
    }

    pub fn evaluate_condition_from(
        &self,
        cond: &Condition,
        controller: usize,
        asked_by: Option<GroupId>,
        ctx: &TriggerContext,
    ) -> bool {
        let source = asked_by.map(|id| self.source_of_ability(id));
        match cond {
            Condition::YourTurn => self.active_player == controller,
            Condition::TargetsMatch(_) => true,
            Condition::ObjectMatches { object, filter } => {
                let named = match object {
                    ObjRef::Source => source,
                    ObjRef::Triggering => ctx.triggering_object.as_ref().map(|o| o.old_group_id),
                    _ => None,
                };
                named.is_some_and(|id| {
                    self.object_matches_or_did(id, filter, source.unwrap_or(id), controller)
                })
            }
            Condition::SourceInZone(zone) => {
                source.and_then(|id| self.zone_of(id)).map(|z| z.kind()) == Some(*zone)
            }
            Condition::SourceNotInZones(zones) => source
                .and_then(|id| self.zone_of(id))
                .is_some_and(|z| !zones.contains(&z.kind())),
            Condition::YouControl(filter) => {
                let opponents = names_opponent(filter);
                self.battlefield.groups.iter().any(|g| {
                    (g.state.controller.0 == controller) != opponents
                        && self
                            .matching_for_condition(g, filter, controller, source)
                            .is_positive()
                })
            }
            Condition::ControlCount { filter, cmp, count } => {
                let opponents = names_opponent(filter);
                let mut total = Qty::ZERO;
                for g in &self.battlefield.groups {
                    if (g.state.controller.0 == controller) != opponents {
                        total += &self.matching_for_condition(g, filter, controller, source);
                    }
                }
                let rhs_val = self.eval_simple_value(count, controller, source, ctx);
                cmp.compare_i64(total.to_i64().unwrap_or(i64::MAX), rhs_val)
            }
            Condition::Compare { lhs, cmp, rhs } => {
                let l_val = self.eval_simple_value(lhs, controller, source, ctx);
                let r_val = self.eval_simple_value(rhs, controller, source, ctx);
                cmp.compare_i64(l_val, r_val)
            }
            Condition::Not(inner) => {
                !self.evaluate_condition_from(inner, controller, asked_by, ctx)
            }
            Condition::LifeTotal { player, cmp, value } => {
                let seat = match player {
                    PlayerRef::You => Some(controller),
                    PlayerRef::TriggeringPlayer | PlayerRef::DefendingPlayer(_) => {
                        ctx.triggering_player
                    }
                    _ => None,
                };
                let wanted = self.eval_simple_value(value, controller, source, ctx);
                seat.and_then(|s| self.players.get(s))
                    .is_some_and(|p| cmp.compare_i64(p.life.to_i64().unwrap_or(0), wanted))
            }
            Condition::Solved => source
                .and_then(|id| self.battlefield.find(id))
                .is_some_and(|g| g.state.solved),
            Condition::EchoDue => source.is_some_and(|id| self.echo_is_due(id)),
            Condition::AsItTriggers(inner) => {
                self.evaluate_condition_from(inner, controller, asked_by, ctx)
            }
            Condition::Paired => source
                .and_then(|id| self.battlefield.find(id)?.state.paired)
                .is_some_and(|pair| self.battlefield.find(pair.with).is_some()),
            Condition::Attached => source
                .and_then(|id| self.battlefield.find(id))
                .is_some_and(|g| g.state.attached_to.is_some()),
            Condition::CanPair(partner) => {
                source.is_some_and(|id| self.can_pair(id, *partner, controller, ctx))
            }
            Condition::Monstrous => source
                .and_then(|id| self.battlefield.find(id))
                .is_some_and(|g| g.state.monstrous),
            Condition::All(all) => all
                .iter()
                .all(|c| self.evaluate_condition_from(c, controller, asked_by, ctx)),
            Condition::ClassLevel { min } => source
                .and_then(|id| self.battlefield.find(id))
                .is_some_and(|g| g.state.class_level.max(1) >= *min),
            Condition::CounterRange { counter, min, max } => {
                let count = source
                    .and_then(|id| self.battlefield.find(id))
                    .and_then(|g| g.state.counters.get(counter))
                    .and_then(|q| q.to_i64())
                    .unwrap_or(0);
                count >= i64::from(*min) && max.is_none_or(|m| count <= i64::from(m))
            }
            Condition::HasCounter { target, counter } => {
                let counters = match target {
                    ObjRef::Source => source.and_then(|id| {
                        self.battlefield
                            .find(id)
                            .or_else(|| self.exile.find(id))
                            .map(|g| g.state.counters.clone())
                            .or_else(|| self.lki.get(id).map(|s| s.state.counters.clone()))
                    }),
                    ObjRef::Triggering => ctx
                        .triggering_object
                        .as_ref()
                        .map(|o| o.state.counters.clone()),
                    _ => None,
                };
                counters
                    .and_then(|c| c.get(counter).cloned())
                    .is_some_and(|q| q.to_i64().unwrap_or(0) > 0)
            }
            Condition::WasKicked { with, times } => {
                self.source_times_kicked(source, with.as_deref()) >= *times
            }
            Condition::WasCastFor(keyword) => self.source_was_cast_for(source, *keyword),
            Condition::AdditionalCostPaid { action } => {
                self.source_additional_cost_paid(source, *action)
            }
            Condition::AttackedThisTurn => self.attacked_this_turn.contains(&controller),
            Condition::HadToAttack => source.is_some_and(|id| {
                self.battlefield
                    .find(id)
                    .map(|g| g.state.had_to_attack)
                    .or_else(|| self.lki.get(id).map(|s| s.state.had_to_attack))
                    .unwrap_or(false)
            }),
            Condition::AllTriggerConditionsThisTurn => {
                if self.turn_events.0 != self.turn_number {
                    return false;
                }
                let Some(stack_gid) = asked_by else {
                    return false;
                };
                let Some(run) = self.stack.find(stack_gid) else {
                    return false;
                };
                let ObjectKind::Ability(ab) = &run.state.kind else {
                    return false;
                };
                let Some(mtg_ir::Ability::Triggered(ta)) = &ab.ability else {
                    return false;
                };
                let branches: &[EventPattern] = match &ta.trigger {
                    Trigger::Event {
                        event: EventPattern::AnyOf(list),
                        ..
                    } => list,
                    Trigger::Event { event, .. } => std::slice::from_ref(event),
                    _ => return false,
                };
                branches.iter().all(|branch| {
                    let src_state = self.battlefield.find(ab.source_group_id).map(|g| &g.state);
                    self.turn_events.1.iter().any(|ev| {
                        self.matches_event_pattern(
                            branch,
                            FilterSource::Object(ab.source_group_id),
                            controller,
                            src_state,
                            ev,
                        )
                        .is_some()
                    })
                })
            }
            Condition::ChoseWord(word) => source.is_some_and(|id| {
                self.battlefield
                    .find(id)
                    .map(|g| &g.state)
                    .or_else(|| self.lki.get(id).map(|s| &s.state))
                    .is_some_and(|state| state.chose_word(word))
            }),
            Condition::CanMeldWith { partner } => {
                source.is_some_and(|id| self.meld_partner(controller, id, partner).is_some())
            }
            Condition::WonClash => self.last_clash_winner == Some(controller),
            Condition::WonVote { choice, or_tied } => self.won_vote(choice, *or_tied),
            Condition::PaidAsEntered => source.is_some_and(|id| {
                self.battlefield
                    .find(id)
                    .map(|g| &g.state)
                    .or_else(|| self.lki.get(id).map(|s| &s.state))
                    .is_some_and(|state| {
                        matches!(state.chosen, Some(mtg_ir::ChosenValue::Paid { paid: true }))
                    })
            }),
            Condition::AbilityResolvedThisTurn(n) => {
                if self.ability_resolutions_this_turn.0 != self.turn_number {
                    return false;
                }
                let Some(stack_gid) = asked_by else {
                    return false;
                };
                let Some(run) = self.stack.find(stack_gid) else {
                    return false;
                };
                let ObjectKind::Ability(ab) = &run.state.kind else {
                    return false;
                };
                let key = (ab.source_group_id, ab.ability_index.unwrap_or(0));
                self.ability_resolutions_this_turn
                    .1
                    .get(&key)
                    .copied()
                    .is_some_and(|count| count == *n)
            }
        }
    }

    fn eval_simple_value(
        &self,
        val: &Value,
        controller: usize,
        source: Option<GroupId>,
        ctx: &TriggerContext,
    ) -> i64 {
        match val {
            Value::Fixed(q) => q.to_i64().unwrap_or(0),
            Value::EventAmount => ctx.amount.as_ref().and_then(|q| q.to_i64()).unwrap_or(0),
            Value::X => 0,
            Value::TimesKicked { with } => {
                i64::from(self.source_times_kicked(source, with.as_deref()))
            }
            Value::CountMatching(filter) => {
                let mut count = Qty::ZERO;
                for g in &self.battlefield.groups {
                    count += &self.matching_for_condition(g, filter, controller, source);
                }
                count.to_i64().unwrap_or(i64::MAX)
            }
            Value::Sum(a, b) => {
                self.eval_simple_value(a, controller, source, ctx)
                    + self.eval_simple_value(b, controller, source, ctx)
            }
            Value::Product(a, b) => {
                self.eval_simple_value(a, controller, source, ctx)
                    * self.eval_simple_value(b, controller, source, ctx)
            }
            Value::Difference(a, b) => {
                self.eval_simple_value(a, controller, source, ctx)
                    - self.eval_simple_value(b, controller, source, ctx)
            }
            Value::Property { of, prop } => match of {
                ObjRef::Source => self.known_property(source, None, prop),
                ObjRef::Triggering => {
                    let snapshot = ctx.triggering_object.as_deref();
                    self.known_property(snapshot.map(|s| s.old_group_id), snapshot, prop)
                }
                ObjRef::AttachedTo => {
                    let attached = source
                        .and_then(|id| {
                            self.battlefield
                                .find(id)
                                .map(|g| g.state.attached_to)
                                .or_else(|| self.lki.get(id).map(|s| s.state.attached_to))
                        })
                        .flatten();
                    match attached {
                        Some(id) => self.known_property(Some(id), None, prop),
                        None => 0,
                    }
                }
                ObjRef::Target(_) | ObjRef::Result(_) | ObjRef::ActedOn(_) | ObjRef::Granter => 0,
            },
            Value::SpellsCastBefore => self.spells_cast_before(source).to_i64().unwrap_or(i64::MAX),
            Value::PermanentsBuriedThisTurn => self
                .permanents_buried_this_turn()
                .to_i64()
                .unwrap_or(i64::MAX),
            Value::ColorsSpentToCast => self.colors_spent_to_cast(source).to_i64().unwrap_or(0),
            Value::Devoured(filter) => self
                .devoured_by(source, filter)
                .to_i64()
                .unwrap_or(i64::MAX),
            Value::Count(_)
            | Value::OtherSpellsCastThisTurn
            | Value::CreaturesAttackedThisTurn
            | Value::VotesFor(_)
            | Value::GreatestPower(_)
            | Value::ChosenAmount
            | Value::CardsDrawnThisTurn(_)
            | Value::DieResult
            | Value::StoredDieSum
            | Value::ExcessDamage
            | Value::LifeLostThisWay
            | Value::OpponentsAttackedThisCombat
            | Value::StickerStat(_)
            | Value::CreaturesBlocking { .. }
            | Value::ColorPairs(_)
            | Value::LinkedExiled(_) => 0,
            Value::CardsInHand => self
                .players
                .get(controller)
                .and_then(|p| p.hand.total_count().to_i64())
                .unwrap_or(0),
            Value::CommanderProperty { player, prop } => self
                .commander_property(player, controller, prop.clone())
                .to_i64()
                .unwrap_or(0),
            Value::CommanderColorIdentityCount(player) => self
                .commander_color_identity_count(player, controller)
                .unwrap_or(Qty::ZERO)
                .to_i64()
                .unwrap_or(0),
            Value::PlayerStat { stat, player } => self
                .eval_player_stat(stat, player, controller)
                .to_i64()
                .unwrap_or(0),
        }
    }

    /// A property of an object as the game knows it now: from its characteristics while it is on
    /// the battlefield and from what was known of it when it left (rule 608.2h) after that.
    /// `snapshot` is what an event recorded of it, used when the object is not on the
    /// battlefield and the last known information has nothing of it.
    pub(crate) fn known_property(
        &self,
        id: Option<GroupId>,
        snapshot: Option<&ObjectSnapshot>,
        prop: &mtg_ir::obj_ref::ObjProperty,
    ) -> i64 {
        use mtg_ir::obj_ref::ObjProperty;
        if let Some(group) = id.and_then(|id| self.battlefield.find(id)) {
            let layered = self.with_characteristics(group, |c| match prop {
                ObjProperty::Power => Some(c.power.unwrap_or(0) as i64),
                ObjProperty::Toughness => Some(c.toughness.unwrap_or(0) as i64),
                ObjProperty::BasePower => Some(c.base_power.or(c.power).unwrap_or(0) as i64),
                ObjProperty::BaseToughness => {
                    Some(c.base_toughness.or(c.toughness).unwrap_or(0) as i64)
                }
                _ => None,
            });
            return layered.unwrap_or_else(|| self.get_object_property(&group.state, prop.clone()));
        }
        let snapshot_knows_more = snapshot.is_some_and(|s| s.types.is_some());
        let Some(last_known) = id
            .and_then(|id| self.lki.get(id))
            .filter(|known| known.types.is_some() || !snapshot_knows_more)
            .or(snapshot)
        else {
            return 0;
        };
        let types = last_known.types.as_ref();
        match prop {
            ObjProperty::Power if types.is_some_and(|t| t.power.is_some()) => {
                types.and_then(|t| t.power).unwrap_or(0) as i64
            }
            ObjProperty::Toughness if types.is_some_and(|t| t.toughness.is_some()) => {
                types.and_then(|t| t.toughness).unwrap_or(0) as i64
            }
            _ => self.get_object_property(&last_known.state, prop.clone()),
        }
    }

    pub fn types_in_play(&self, id: GroupId) -> Option<crate::zone::SnapshotTypes> {
        let group = self.battlefield.find(id)?;
        Some(self.snapshot_types(id, &group.state, &self.compute_characteristics(group)))
    }

    pub(crate) fn snapshot_types(
        &self,
        id: GroupId,
        state: &ObjectState,
        chars: &crate::continuous::ComputedCharacteristics,
    ) -> crate::zone::SnapshotTypes {
        let mut keywords = chars.keywords.clone();
        for ability in chars.iter_abilities() {
            if let mtg_ir::Ability::KeywordWith(ka) = ability
                && !keywords.contains(&ka.kind)
            {
                keywords.push(ka.kind);
            }
        }
        crate::zone::SnapshotTypes {
            modified: state.has_counters() || chars.modified_by_attachment,
            card_types: chars.card_types.clone(),
            supertypes: chars.supertypes.clone(),
            subtypes: chars.subtypes.clone(),
            colors: chars.colors.clone(),
            power: chars.power,
            toughness: chars.toughness,
            attachments: self
                .battlefield
                .groups
                .iter()
                .filter(|g| g.state.attached_to == Some(id))
                .map(|g| g.id)
                .collect(),
            keywords,
            triggers: chars
                .abilities
                .iter()
                .enumerate()
                .filter(|(_, entry)| triggered_abilities(&entry.ability).next().is_some())
                .map(|(index, entry)| (index, entry.clone()))
                .collect(),
        }
    }

    pub fn snapshot_has_type(&self, snapshot: &ObjectSnapshot, card_type: CardType) -> bool {
        match &snapshot.types {
            Some(types) => types.card_types.contains(&card_type),
            None => self
                .get_card_def(&snapshot.state.kind)
                .is_some_and(|d| d.seen_face(&snapshot.state).card_types.contains(&card_type)),
        }
    }

    pub fn record_battlefield_lki(&mut self, id: GroupId, mut state: ObjectState) {
        let types = self.types_in_play(id);
        if let Some(group) = self.battlefield.find(id) {
            state.controller = PlayerId(self.effective_controller(group));
        }
        self.lki
            .record_with_types(id, state, ZoneId::Battlefield, types);
    }

    pub(crate) fn record_leaving_together(&mut self, leaving: &[(GroupId, Qty, ObjectState)]) {
        for (id, _, state) in leaving {
            self.record_battlefield_lki(*id, state.clone());
        }
        let ids: Vec<GroupId> = leaving.iter().map(|(id, ..)| *id).collect();
        self.hold_replacements_of(&ids);
    }

    fn event_object_known(&self, event: &GameEvent) -> bool {
        let GameEventKind::ZoneChange { object, from, to } = &event.kind else {
            return true;
        };
        if *from == ZoneId::Battlefield {
            return true;
        }
        let landed = self
            .lki
            .moved_to(*object)
            .filter(|(zone, _)| zone == to)
            .map_or(*object, |(_, group)| group);
        self.snapshot_object(landed, *to).is_some() || self.lki.get(landed).is_some()
    }

    fn snapshot_card(&self, id: GroupId) -> Option<ObjectSnapshot> {
        self.snapshot_object(id, self.zone_of(id)?)
    }

    pub fn snapshot_object(&self, id: GroupId, zone: ZoneId) -> Option<ObjectSnapshot> {
        let state = match zone {
            ZoneId::Battlefield => self.battlefield.find(id).map(|g| self.state_in_play(g)),
            ZoneId::Stack => self.stack.find(id).map(|g| g.state.clone()),
            ZoneId::Hand(s) => self.players.get(s)?.hand.find(id).map(|g| g.state.clone()),
            ZoneId::Graveyard(s) => self
                .players
                .get(s)?
                .graveyard
                .find(id)
                .map(|g| g.state.clone()),
            ZoneId::Exile => self.exile.find(id).map(|g| g.state.clone()),
            ZoneId::Library(s) => self
                .players
                .get(s)?
                .library
                .find(id)
                .map(|g| g.state.clone()),
            ZoneId::Command => self.command.find(id).map(|g| g.state.clone()),
        }?;

        let types = if zone == ZoneId::Battlefield {
            self.types_in_play(id)
        } else {
            None
        };
        Some(ObjectSnapshot {
            old_group_id: id,
            state,
            zone,
            types,
        })
    }

    pub fn snapshot_matches_filter(
        &self,
        snapshot: &ObjectSnapshot,
        filter: &Filter,
        source: impl Into<FilterSource>,
        source_controller: usize,
    ) -> bool {
        let source = source.into();
        let source_gid = source.group();
        match filter {
            Filter::SelfRef => source == FilterSource::Object(snapshot.old_group_id),
            Filter::AttachedToSelf => {
                let source_attached = self
                    .battlefield
                    .find(source_gid)
                    .map(|g| g.state.attached_to)
                    .or_else(|| self.lki.get(source_gid).map(|s| s.state.attached_to))
                    .flatten();
                let was_attached = snapshot
                    .types
                    .as_ref()
                    .is_some_and(|t| t.attachments.contains(&source_gid));
                was_attached
                    || snapshot.state.attached_to == Some(source_gid)
                    || source_attached == Some(snapshot.old_group_id)
            }
            Filter::Controller(tc) => match tc {
                TargetController::You => snapshot.state.controller.0 == source_controller,
                TargetController::Opponent => snapshot.state.controller.0 != source_controller,
            },
            Filter::Owner(tc) => match tc {
                TargetController::You => snapshot.state.owner.0 == source_controller,
                TargetController::Opponent => snapshot.state.owner.0 != source_controller,
            },
            Filter::And(parts) => parts
                .iter()
                .all(|f| self.snapshot_matches_filter(snapshot, f, source, source_controller)),
            Filter::Or(parts) => parts
                .iter()
                .any(|f| self.snapshot_matches_filter(snapshot, f, source, source_controller)),
            Filter::Not(inner) => {
                !self.snapshot_matches_filter(snapshot, inner, source, source_controller)
            }
            Filter::CreatedWithSource => snapshot.state.put_with == Some(source_gid),
            Filter::HauntedBySource => snapshot.state.haunted_by.contains(&source_gid),
            Filter::AssimilatedWithSource => snapshot.state.assimilated_with == Some(source_gid),
            Filter::ChosenColor => {
                match self
                    .battlefield
                    .find(source_gid)
                    .and_then(|g| g.state.chosen.as_ref())
                {
                    Some(mtg_ir::ChosenValue::Color { color: c }) => self.snapshot_matches_filter(
                        snapshot,
                        &Filter::Color(*c),
                        source,
                        source_controller,
                    ),
                    _ => false,
                }
            }
            Filter::ChosenName => {
                let wanted = self
                    .battlefield
                    .find(source_gid)
                    .and_then(|g| g.state.chosen.as_ref()?.name_key());
                wanted.is_some_and(|wanted| {
                    crate::continuous::ComputedCharacteristics::from_base(
                        &snapshot.state,
                        self.catalog.as_ref(),
                    )
                    .name_key()
                        == Some(wanted)
                })
            }
            Filter::ChosenType => {
                let Some(chosen) = self
                    .battlefield
                    .find(source_gid)
                    .and_then(|g| g.state.chosen.as_ref())
                else {
                    return false;
                };
                match snapshot.types.as_ref() {
                    Some(t) => chosen.is_type_of(&t.card_types, &t.subtypes),
                    None => {
                        let printed = crate::continuous::ComputedCharacteristics::from_base(
                            &snapshot.state,
                            self.catalog.as_ref(),
                        );
                        chosen.is_type_of(&printed.card_types, &printed.subtypes)
                    }
                }
            }
            Filter::PropertyCompare { prop, cmp, value }
                if snapshot.types.as_ref().is_some_and(|t| {
                    matches!(prop, mtg_ir::obj_ref::ObjProperty::Power) && t.power.is_some()
                        || matches!(prop, mtg_ir::obj_ref::ObjProperty::Toughness)
                            && t.toughness.is_some()
                }) =>
            {
                let types = snapshot.types.as_ref();
                let actual = match prop {
                    mtg_ir::obj_ref::ObjProperty::Power => types.and_then(|t| t.power),
                    _ => types.and_then(|t| t.toughness),
                }
                .unwrap_or(0);
                let mtg_ir::obj_ref::Value::Fixed(wanted) = &**value else {
                    return false;
                };
                cmp.compare_i64(i64::from(actual), wanted.to_i64().unwrap_or(0))
            }
            Filter::TougherThanPower if snapshot.types.is_some() => snapshot
                .types
                .as_ref()
                .is_some_and(|types| types.toughness > types.power),
            Filter::HasKeyword(kind) if snapshot.types.is_some() => snapshot
                .types
                .as_ref()
                .is_some_and(|types| types.keywords.contains(kind)),
            Filter::PropertyCompare { .. }
            | Filter::DealtDamageThisTurn
            | Filter::Blocking
            | Filter::Unblocked
            | Filter::BandedWithSource
            | Filter::PairedWithSource
            | Filter::ConvokedSource
            | Filter::CrewedSource
            | Filter::SaddledSource
            | Filter::Stickered
            | Filter::SameNameAsSelf
            | Filter::DifferentNameThanSelf
            | Filter::ControlledByPlayer(_)
            | Filter::ControlledBy(_)
            | Filter::OwnedByPlayer(_)
            | Filter::Token
            | Filter::Commander
            | Filter::FaceDown
            | Filter::Transformed
            | Filter::RingBearer
            | Filter::Suspected
            | Filter::InChosenSector
            | Filter::InSector(_)
            | Filter::Renowned
            | Filter::Kicked
            | Filter::Harnessed
            | Filter::Saddled
            | Filter::CantBeBeamedUp
            | Filter::TougherThanPower
            | Filter::HasKeyword(_)
            | Filter::ActivatedThisTurn => self.state_matches_filter(
                &snapshot.state,
                filter,
                Some(source_gid),
                source_controller,
            ),
            Filter::Modified => snapshot.types.as_ref().is_some_and(|t| t.modified),
            leaf => match &snapshot.types {
                Some(types) => leaf
                    .matches_static(
                        &types.card_types,
                        &types.supertypes,
                        &types.subtypes,
                        &types.colors,
                        snapshot.state.tapped,
                        snapshot.state.controller.0 == source_controller,
                    )
                    .unwrap_or(true),
                None => self.state_matches_filter(
                    &snapshot.state,
                    filter,
                    Some(source_gid),
                    source_controller,
                ),
            },
        }
    }

    pub(crate) fn pending_trigger_source_name(&self, pt: &PendingTrigger) -> String {
        if let Some(name) = Self::inherent_source_name(pt.source_group_id) {
            return name.to_string();
        }
        pt.source_card_id
            .as_deref()
            .map(|id| self.card_name(id))
            .unwrap_or_else(|| self.group_name(pt.source_group_id))
    }

    pub(crate) fn pending_trigger_text(&self, pt: &PendingTrigger) -> String {
        let source = pt
            .source_snapshot
            .as_ref()
            .and_then(|snap| self.get_card_def(&snap.state.kind))
            .or_else(|| {
                pt.source_card_id
                    .as_deref()
                    .and_then(|id| self.catalog.peek(id))
                    .cloned()
            });
        let wanted = mtg_ir::Ability::Triggered(pt.ability.clone());
        self.source_ability_text(pt.source_group_id, source, Some(pt.ability_index), &wanted)
    }

    pub fn process_pending_triggers_apnap(&mut self) -> Option<DecisionRequest> {
        self.pending_triggers
            .retain(|pt| !self.players[pt.controller].lost);
        if self.pending_triggers.is_empty() {
            self.release_pins();
            return None;
        }

        let player_count = self.players.len();

        for i in 0..player_count {
            let seat = (self.active_player + i) % player_count;
            if self.players[seat].lost {
                continue;
            }

            let indices: Vec<usize> = self
                .pending_triggers
                .iter()
                .enumerate()
                .filter(|(_, pt)| pt.controller == seat)
                .map(|(idx, _)| idx)
                .collect();

            if indices.is_empty() {
                continue;
            }

            let origin = |idx: usize| {
                let trigger = &self.pending_triggers[idx];
                (trigger.source_group_id, &trigger.ability)
            };
            let need_ordering = indices.iter().any(|&idx| origin(idx) != origin(indices[0]))
                && !indices
                    .iter()
                    .all(|&idx| self.pending_triggers[idx].ordered);

            if need_ordering {
                let mut distinct_groups: Vec<TriggerGroupView> = Vec::new();
                for &idx in &indices {
                    let pt = &self.pending_triggers[idx];
                    distinct_groups.push(TriggerGroupView {
                        source_id: pt.source_group_id,
                        source_name: self.pending_trigger_source_name(pt),
                        ability_index: pt.ability_index,
                        qty: pt.qty.clone(),
                        text: self.pending_trigger_text(pt),
                    });
                }

                let req = DecisionRequest::OrderTriggers {
                    seat,
                    groups: distinct_groups,
                };
                self.pending_request = Some(req.clone());
                return Some(req);
            }

            let pt_idx = indices[0];
            let pt = self.pending_triggers.remove(pt_idx);

            if pt
                .ability
                .effects
                .iter()
                .any(|e| matches!(e, Effect::Modal(_)))
            {
                return self.begin_modal_trigger(pt);
            }

            if pt.is_mana_ability() {
                self.resolve_triggered_mana_ability(&pt);
                return self.process_pending_triggers_apnap();
            }

            let mut target_specs = Vec::new();
            for eff in &pt.bound_effects() {
                target_specs.extend(eff.targets_for_modes(&[]).into_iter().cloned());
            }

            let choosable = self.targets_choosable(
                pt.controller,
                Some(Source::ability_of(pt.source_group_id)),
                &target_specs,
            );
            let target_specs = self.target_slots_to_ask(
                pt.controller,
                target_specs,
                Source::ability_of(pt.source_group_id),
            );
            if target_specs.is_empty() {
                self.put_triggered_ability_on_stack_with_targets(pt, Vec::new());
                return self.process_pending_triggers_apnap();
            }

            let mut legal_choices = Vec::new();
            let mut no_legal = false;
            for spec in &target_specs {
                let choices = self.get_legal_target_choices(
                    pt.controller,
                    &spec.filter,
                    Some(Source::ability_of(pt.source_group_id)),
                );
                if choices.is_empty() && !spec.up_to {
                    no_legal = true;
                    break;
                }
                legal_choices.push(choices);
            }

            if no_legal || !choosable {
                return self.process_pending_triggers_apnap();
            }
            if Self::nothing_to_target(&target_specs, &legal_choices) {
                self.put_triggered_ability_on_stack_with_targets(pt, Vec::new());
                return self.process_pending_triggers_apnap();
            }

            let mut pt = pt;
            let may_decline = target_specs
                .iter()
                .zip(&legal_choices)
                .any(|(spec, legal)| spec.up_to && !legal.is_empty());
            let opponent_picks = target_specs
                .iter()
                .any(|s| s.chooser != mtg_ir::target::TargetChooser::Controller);
            let has_a_choice = legal_choices.iter().any(|c| match c[..] {
                [TargetChoice::Object(id)] => {
                    self.battlefield.find(id).is_some_and(|g| g.qty > Qty::ONE)
                }
                _ => c.len() > 1,
            });
            if has_a_choice && pt.qty > Qty::ONE && pt.qty <= MAX_SEPARATE_TARGET_CHOICES {
                let rest = PendingTrigger {
                    qty: &pt.qty - &Qty::ONE,
                    ordered: true,
                    ..pt.clone()
                };
                pt.qty = Qty::ONE;
                self.pending_triggers.insert(pt_idx, rest);
            }
            if !opponent_picks
                && !may_decline
                && !pt.ability.optional
                && legal_choices.iter().all(|c| c.len() <= 1)
            {
                let chosen_targets: Vec<TargetChoice> = legal_choices
                    .into_iter()
                    .map(|c| c.first().copied().unwrap_or(TargetChoice::Skipped))
                    .collect();
                self.put_triggered_ability_on_stack_with_targets(pt, chosen_targets);
                return self.process_pending_triggers_apnap();
            }

            let asker = crate::target_choice::Asker {
                source_name: self.pending_trigger_source_name(&pt),
                text: self.pending_trigger_text(&pt),
            };
            let req = self.targets_request(
                pt.controller,
                pt.source_group_id,
                target_specs,
                legal_choices,
                false,
                asker,
            );
            self.pending_trigger = Some(pt);
            self.pending_request = Some(req.clone());
            return Some(req);
        }

        None
    }

    pub fn put_triggered_ability_on_stack_with_targets(
        &mut self,
        pt: PendingTrigger,
        chosen_targets: Vec<TargetChoice>,
    ) {
        if pt.is_mana_ability() {
            self.resolve_triggered_mana_ability(&pt);
            return;
        }

        let enters_x = matches!(
            &pt.ability.trigger,
            mtg_ir::trigger::Trigger::Event {
                event: mtg_ir::trigger::EventPattern::ZoneChange {
                    to: Some(mtg_ir::zone::ZoneKind::Battlefield),
                    ..
                } | mtg_ir::trigger::EventPattern::TurnedFaceUp { .. },
                ..
            }
        )
        .then(|| {
            pt.source_snapshot
                .as_ref()
                .and_then(|s| s.state.x_value.clone())
        })
        .flatten();
        // Targets that the engine chose itself (a single legal choice) were never held by a
        // player's answer, so they are held here, like the ones the player picked.
        let chosen_targets = self.hold_targets(chosen_targets);
        let granter = self.pin_granter_if_needed(pt.granter, &pt.ability);
        let effects = pt.bound_effects();
        let ab_on_stack = AbilityOnStack {
            source_group_id: pt.source_group_id,
            source_card_id: pt.source_card_id,
            source_snapshot: pt.source_snapshot,
            ability_index: Some(pt.ability_index),
            ability: Some(mtg_ir::Ability::Triggered(pt.ability.clone())),
            kind: AbilityKind::Triggered,
            controller: PlayerId(pt.controller),
            targets: chosen_targets.clone(),
            chosen_modes: Vec::new(),
            x_value: enters_x.or(pt.x_value),
            effects,
            trigger_context: Some(pt.trigger_context),
            granter,
            copy_link: pt.copy_link,
            joins_attack: None,
            stationed_by: None,
        };

        let mut stack_state = ObjectState::new_ability(ab_on_stack, PlayerId(pt.controller));
        self.note_crime_if_committed(pt.controller, &chosen_targets);
        stack_state.targets = chosen_targets;

        let trigger_name = self.public_object_name(&stack_state);
        self.log_events.push(crate::game::LogEvent::Note(format!(
            "{trigger_name} triggers"
        )));
        let new_gid = self.gen_group_id();
        let new_gid = self
            .stack
            .push_top(Group::new(new_gid, pt.qty, stack_state));
        self.hold_acted_on(new_gid);
        self.emit_becomes_target(new_gid, &[]);
        self.trigger_ward(new_gid);
        self.stack_just_resolved = false;
        self.consecutive_passes = 0;
        if self.priority_player.is_none() {
            self.priority_player = Some(self.active_player);
        }
    }

    pub fn put_triggered_ability_on_stack(&mut self, pt: PendingTrigger) {
        let mut target_specs = Vec::new();
        for eff in &pt.bound_effects() {
            target_specs.extend(eff.targets_for_modes(&[]).into_iter().cloned());
        }
        let mut chosen_targets = Vec::new();
        if !target_specs.is_empty() {
            for spec in &target_specs {
                let choices = self.get_legal_target_choices(
                    pt.controller,
                    &spec.filter,
                    Some(Source::ability_of(pt.source_group_id)),
                );
                match choices.first() {
                    Some(choice) => chosen_targets.push(*choice),
                    None if spec.up_to => chosen_targets.push(TargetChoice::Skipped),
                    None => return,
                }
            }
        }
        self.put_triggered_ability_on_stack_with_targets(pt, chosen_targets);
    }
}

const MAX_SEPARATE_TARGET_CHOICES: Qty = Qty::Small(32);

fn names_opponent(filter: &Filter) -> bool {
    match filter {
        Filter::Controller(mtg_ir::filter::TargetController::Opponent) => true,
        Filter::And(parts) | Filter::Or(parts) => parts.iter().any(names_opponent),
        _ => false,
    }
}

impl Game {
    pub(crate) fn apply_order_triggers(&mut self, order: Vec<usize>) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let (seat, groups_len) = match req {
            DecisionRequest::OrderTriggers { seat, groups } => (*seat, groups.len()),
            _ => {
                return Err(DecisionError::InvalidDecision(
                    "OrderTriggers is only valid when ordering triggers".to_string(),
                ));
            }
        };

        if order.len() != groups_len {
            return Err(DecisionError::InvalidDecision(
                "Order list length must match trigger groups length".to_string(),
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for &idx in &order {
            if idx >= groups_len || !seen.insert(idx) {
                return Err(DecisionError::InvalidDecision(
                    "Order must be a valid permutation of trigger indices".to_string(),
                ));
            }
        }

        let mut player_triggers: Vec<crate::triggers::PendingTrigger> = Vec::new();
        let mut other_triggers: Vec<crate::triggers::PendingTrigger> = Vec::new();
        for pt in self.pending_triggers.drain(..) {
            if pt.controller == seat {
                player_triggers.push(pt);
            } else {
                other_triggers.push(pt);
            }
        }
        let mut ordered_triggers: Vec<crate::triggers::PendingTrigger> = Vec::new();
        for &idx in &order {
            let mut pt = player_triggers[idx].clone();
            pt.ordered = true;
            ordered_triggers.push(pt);
        }
        ordered_triggers.extend(other_triggers);
        self.pending_triggers = ordered_triggers;

        self.decision_log.push(Decision::OrderTriggers { order });
        if let Some(req) = self.process_pending_triggers_apnap() {
            self.pending_request = Some(req);
        }
        Ok(())
    }
}

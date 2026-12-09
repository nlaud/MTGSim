use crate::ability_piles::{OnceKey, once_key, same_event_for};
use crate::catalog::CardType;
use crate::decision::{Decision, DecisionError};
use crate::decision::{DecisionRequest, TriggerGroupView};
use crate::events::{GameEvent, GameEventKind, TriggerContext};
use crate::game::Game;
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

/// A delayed triggered ability (rule 603.7).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelayedTrigger {
    pub id: u64,
    pub source: GroupId,
    pub controller: usize,
    pub ability: TriggeredAbility,
    pub one_shot: bool,
    pub until_end_of_turn: bool,
    /// The object that "that creature" names in the ability, as it was when the delayed
    /// ability was created (rule 603.7c). It only counts while that same object is still on
    /// the battlefield: an object that left and came back is a new one.
    #[serde(default)]
    pub object: Option<Box<ObjectSnapshot>>,
    /// The X of the spell or ability that created it (rule 107.3n).
    pub x_value: Option<Qty>,
    /// The object that granted the ability that created it (rule 201.5a).
    pub granter: Option<crate::granter::Granter>,
}

/// A granted triggered ability given to a permanent (until end of turn or permanent).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantedTrigger {
    pub target: GroupId,
    pub ability: TriggeredAbility,
    pub until_end_of_turn: bool,
    /// The object that granted this trigger, when the trigger names it (rule 201.5a).
    #[serde(default)]
    pub granter: Option<crate::granter::Granter>,
}

/// A triggered ability that has fired and is waiting to be put on the stack (rule 603.3).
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
    /// The X of the spell or ability that created a delayed trigger (rule 107.3n).
    pub x_value: Option<Qty>,
    /// The object that granted this trigger, when the trigger names it (rule 201.5a).
    pub granter: Option<crate::granter::Granter>,
    /// The copy effect that created this trigger when it came from a copy (rule 707.7).
    pub copy_link: Option<u64>,
}

impl Game {
    /// What a granted triggered ability means by its granter, when it names it (rule 201.5a).
    fn trigger_granter(
        &self,
        ability: &TriggeredAbility,
        source: Option<GroupId>,
    ) -> Option<crate::granter::Granter> {
        source
            .filter(|_| crate::granter::names_granter(ability))
            .map(|id| self.granter_of_source(id))
    }

    /// The abilities a permanent has now, after copy effects, granted abilities and lost
    /// abilities (rules 613.1f, 707.2). A permanent that entered as a copy has the abilities
    /// of what it copies, so its enters triggers fire.
    /// Each comes with the object that granted it, if one did.
    pub(crate) fn battlefield_abilities_with_links(
        &self,
        index: usize,
    ) -> (Vec<mtg_ir::Ability>, Vec<Option<GroupId>>, Vec<Option<u64>>) {
        let group = &self.battlefield.groups[index];
        if !self.has_card_def(&group.state.kind) {
            return (Vec::new(), Vec::new(), Vec::new());
        }
        self.with_characteristics(group, |c| {
            (
                c.abilities.clone(),
                c.ability_granters.clone(),
                c.ability_copies.clone(),
            )
        })
    }

    /// Collects all triggers that match recent game events and step transitions.
    pub fn collect_triggers(&mut self) {
        self.check_state_triggers();
        self.detect_control_changes();
        self.release_held_exiles();
        if self.game_events.is_empty() {
            return;
        }

        let events = std::mem::take(&mut self.game_events);
        if self.turn_events.0 != self.turn_number {
            self.turn_events.0 = self.turn_number;
            self.turn_events.1.clear();
        }
        self.turn_events.1.extend(events.iter().cloned());
        // Permanents that left the battlefield together see each other leave (rule 603.10a).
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
        let mut once = HashSet::new();
        for event in &events {
            self.collect_inherent_event_triggers(event);
            self.collect_initiative_event_triggers(event);
            self.collect_speed_trigger(event);
            self.collect_siege_defeat_trigger(event);
            self.collect_event_triggers(event, &left, &mut once);
        }
    }

    /// Sieges have the intrinsic ability that exiles the defeated Siege and lets its
    /// controller cast it transformed without paying its mana cost (rule 310.12b).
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

    /// Notices permanents that changed controller since triggers were last collected and
    /// records an event for each (rule 603.10d).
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
            self.game_events.push(GameEvent {
                kind: GameEventKind::ControlLost { object, from, to },
                qty: Qty::ONE,
            });
        }
        self.controllers_seen = now;
    }

    /// Resolves at once the triggered mana abilities that a mana ability has just set off,
    /// without waiting for priority and without the stack (rules 605.4a, 605.1b). Other
    /// triggers stay pending for the next time a player would receive priority.
    pub(crate) fn resolve_mana_triggers(&mut self) {
        self.collect_triggers();
        let mut index = 0;
        while index < self.pending_triggers.len() {
            let pt = &self.pending_triggers[index];
            let is_mana_trigger = !pt.ability.effects.is_empty()
                && pt
                    .ability
                    .effects
                    .iter()
                    .all(|e| e.added_mana().is_some() && e.target_spec().is_none());
            if !is_mana_trigger {
                index += 1;
                continue;
            }
            let pt = self.pending_triggers.remove(index);
            // Several identical triggers were merged into one with a count.
            let times = pt.qty.to_i64().unwrap_or(1).max(1);
            for _ in 0..times {
                let mut ctx = crate::resolution::ResolutionContext::new(pt.source_group_id, vec![]);
                ctx.trigger_context = Some(pt.trigger_context.clone());
                for eff in &pt.ability.effects {
                    self.execute_effect(eff, pt.controller, &mut ctx);
                }
            }
        }
    }

    /// Triggers the state triggers whose game state is true now (rule 603.8). One that is
    /// already waiting or on the stack does not trigger again until it has left them.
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
            let (abilities, granters, copy_links) = self.battlefield_abilities_with_links(g_idx);
            for (ab_idx, ab) in abilities.iter().enumerate() {
                let mtg_ir::Ability::Triggered(ta) = ab else {
                    continue;
                };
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
                        || self.stack.runs.iter().any(|run| match &run.state.kind {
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
                    pile.clone(),
                    self.trigger_granter(ta, granters.get(ab_idx).copied().flatten()),
                    copy_links.get(ab_idx).copied().flatten(),
                );
            }
        }
        for src in self.off_battlefield_trigger_sources() {
            for (ab_idx, ta) in &src.abilities {
                let Trigger::State(cond) = &ta.trigger else {
                    continue;
                };
                let waiting = self
                    .pending_triggers
                    .iter()
                    .any(|pt| pt.source_group_id == src.gid && pt.ability_index == *ab_idx)
                    || self.pending_trigger.as_ref().is_some_and(|pt| {
                        pt.source_group_id == src.gid && pt.ability_index == *ab_idx
                    })
                    || self.stack.runs.iter().any(|run| match &run.state.kind {
                        ObjectKind::Ability(a) => {
                            a.source_group_id == src.gid && a.ability_index == Some(*ab_idx)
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
                    *ab_idx,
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

    /// Checks triggers that fire at the beginning of a step or phase (rule 603.1).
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
        // Rule 505.1b: the ordinal of a main phase counts the main phases of this turn.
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
        let step_matches = |p: StepPattern| p == step_pattern || Some(p) == ordinal_pattern;

        // Check battlefield permanents
        for g_idx in 0..self.battlefield.groups.len() {
            let (gid, ctrl, card_id, pile) = {
                let g = &self.battlefield.groups[g_idx];
                let cid = match &g.state.kind {
                    ObjectKind::Card(id) => Some(id.clone()),
                    _ => None,
                };
                (g.id, self.effective_controller(g), cid, g.qty.clone())
            };

            let (abilities, granters, copy_links) = self.battlefield_abilities_with_links(g_idx);

            for (ab_idx, ab) in abilities.iter().enumerate() {
                let mtg_ir::Ability::Triggered(ta) = ab else {
                    continue;
                };
                let granter = self.trigger_granter(ta, granters.get(ab_idx).copied().flatten());
                let copy_link = copy_links.get(ab_idx).copied().flatten();

                if let Trigger::Phase {
                    step: p_step,
                    whose,
                } = &ta.trigger
                {
                    if step_matches(*p_step)
                        && self.matches_player_filter(whose, ctrl, self.active_player)
                    {
                        self.try_add_pending_trigger(
                            gid,
                            card_id.clone(),
                            ab_idx,
                            ta.clone(),
                            ctrl,
                            TriggerContext::default(),
                            pile.clone(),
                            granter,
                            copy_link,
                        );
                    }
                }
            }
        }

        // Objects outside the battlefield whose abilities work where they are (rule 113.6)
        for src in self.off_battlefield_trigger_sources() {
            for (ab_idx, ta) in &src.abilities {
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
                        *ab_idx,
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

        // Check delayed triggers
        let mut fired_delayed = Vec::new();
        for (idx, dt) in self.delayed_triggers.iter().enumerate() {
            if let Trigger::Phase {
                step: p_step,
                whose,
            } = &dt.ability.trigger
            {
                if step_matches(*p_step)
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

        // Check granted triggers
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
                    if step_matches(*p_step)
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

    /// The context a delayed triggered ability fires with: the object it was made for, when
    /// that object is still the same permanent (rule 603.7c).
    fn delayed_trigger_context(&self, dt: &DelayedTrigger) -> TriggerContext {
        let mut ctx = TriggerContext::default();
        if let Some(snapshot) = &dt.object
            && self.battlefield.find(snapshot.old_group_id).is_some()
        {
            ctx.triggering_object = Some(snapshot.clone());
        }
        ctx
    }

    /// Evaluates game events against battlefield, graveyard, delayed, and granted triggers.
    /// `left` has the permanents that left the battlefield in these events, and `once` the
    /// "one or more" abilities that these events triggered already.
    fn collect_event_triggers(
        &mut self,
        event: &GameEvent,
        left: &[(GroupId, Qty)],
        once: &mut HashSet<OnceKey>,
    ) {
        // 1. Permanents on the battlefield
        for g_idx in 0..self.battlefield.groups.len() {
            let (gid, ctrl, card_id, state, qty) = {
                let g = &self.battlefield.groups[g_idx];
                let cid = match &g.state.kind {
                    ObjectKind::Card(id) => Some(id.clone()),
                    _ => None,
                };
                // A permanent that changed controller looks back to who had it before
                // (rule 603.10d).
                let ctrl = match &event.kind {
                    GameEventKind::ControlLost { object, from, .. } if *object == g.id => *from,
                    _ => self.effective_controller(g),
                };
                (g.id, ctrl, cid, self.state_in_play(g), g.qty.clone())
            };

            let (abilities, granters, copy_links) = self.battlefield_abilities_with_links(g_idx);

            for (ab_idx, ab) in abilities.iter().enumerate() {
                let mtg_ir::Ability::Triggered(ta) = ab else {
                    continue;
                };
                let granter = self.trigger_granter(ta, granters.get(ab_idx).copied().flatten());
                let copy_link = copy_links.get(ab_idx).copied().flatten();

                if let Some((ctx, trigger_qty)) =
                    self.pile_event_triggers(ta, gid, &qty, ctrl, &state, event)
                    && once_key(ta, gid, ab_idx, event).is_none_or(|key| once.insert(key))
                {
                    // Effects that make it trigger an additional time (rule 603.2d).
                    let extra = self.additional_trigger_times(
                        self.battlefield.groups.get(g_idx),
                        &state,
                        event,
                    );
                    let trigger_qty = &trigger_qty * &Qty::from(i64::from(1 + extra));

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
                }
            }
        }

        // 1b. Objects outside the battlefield whose abilities work where they are (rule 113.6)
        for src in self.off_battlefield_trigger_sources() {
            for (ab_idx, ta) in &src.abilities {
                // "When you cast this spell" looks only at the spell itself.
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
                ) && once_key(ta, src.gid, *ab_idx, event).is_none_or(|key| once.insert(key))
                {
                    self.try_add_pending_trigger(
                        src.gid,
                        src.card_id.clone(),
                        *ab_idx,
                        ta.clone(),
                        src.controller,
                        ctx,
                        trigger_qty,
                        None,
                        None,
                    );
                }
            }
        }

        // 2. Look-back LKI triggers (Rule 603.10): leaves-the-battlefield and dies triggers
        // on objects that just left the battlefield.
        let lki_object = match &event.kind {
            GameEventKind::ZoneChange { object, from, .. } if *from == ZoneId::Battlefield => {
                Some(*object)
            }
            GameEventKind::Death { object } => Some(*object),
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
                if let Some(def) = self.get_card_def(&snapshot.state.kind) {
                    // Abilities that effects gave it count, as it last had them (rule 603.10a).
                    // Who granted each ability, which a granted ability may need to know
                    // (rules 201.5a and 607.5).
                    let (mut lki_abilities, lki_granters, lki_copy_links): (
                        Vec<mtg_ir::Ability>,
                        Vec<Option<GroupId>>,
                        Vec<Option<u64>>,
                    ) = if snapshot.state.applied_effects.is_empty() {
                        let abilities = def.active_face(&snapshot.state).abilities.clone();
                        let token_granter = match &snapshot.state.kind {
                            ObjectKind::Token(token) => token.granter,
                            _ => None,
                        };
                        let granters = vec![token_granter; abilities.len()];
                        let copy_links = vec![None; abilities.len()];
                        (abilities, granters, copy_links)
                    } else {
                        let group = Group::new(object, Qty::ONE, snapshot.state.clone());
                        let chars = self.compute_characteristics(&group);
                        (
                            chars.abilities,
                            chars.ability_granters,
                            chars.ability_copies,
                        )
                    };
                    // A merged permanent has the abilities of each of its components
                    // (rule 702.140e).
                    if !snapshot.state.face_down && snapshot.state.applied_effects.is_empty() {
                        for part in &snapshot.state.merged {
                            if part.face_down {
                                continue;
                            }
                            if let Some(part_def) = self.get_card_def(&part.kind) {
                                let mut part_state = snapshot.state.clone();
                                part_state.current_face = part.current_face;
                                lki_abilities
                                    .extend(part_def.active_face(&part_state).abilities.clone());
                            }
                        }
                    }
                    for (ab_idx, ab) in lki_abilities.iter().enumerate() {
                        let mtg_ir::Ability::Triggered(ta) = ab else {
                            continue;
                        };

                        if let Some((ctx, trigger_qty)) = self.pile_event_triggers(
                            ta,
                            snapshot.old_group_id,
                            &pile,
                            ctrl,
                            &snapshot.state,
                            event,
                        ) && once_key(ta, snapshot.old_group_id, ab_idx, event)
                            .is_none_or(|key| once.insert(key))
                        {
                            let extra = self.additional_trigger_times(None, &snapshot.state, event);
                            let trigger_qty = &trigger_qty * &Qty::from(i64::from(1 + extra));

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
                                granter: self.trigger_granter(
                                    ta,
                                    lki_granters.get(ab_idx).copied().flatten(),
                                ),
                                copy_link: lki_copy_links.get(ab_idx).copied().flatten(),
                            };
                            // Rule 800.4d: no triggered ability controlled by a player who left is put on stack
                            if !self.players[ctrl].lost {
                                self.pending_triggers.push(pt);
                            }
                        }
                    }
                }
            }
        }

        // 3. Delayed triggers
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
        // Granted triggered abilities are part of the computed abilities checked above, so
        // they are not checked a second time here.
    }

    #[allow(clippy::too_many_arguments)]
    fn try_add_pending_trigger(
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
        // Intervening "if" clause check at trigger time (rule 603.4)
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

        // Frequency limit check (e.g. once each turn)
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

        // Rule 800.4d: no triggered ability controlled by a player who left is put on stack
        if self.players[controller].lost {
            return;
        }

        // Record trigger occurrence
        if let Some(g) = self.battlefield.find_mut(source_group_id) {
            *g.state.triggers_this_turn.entry(ability_index).or_insert(0) += 1;
        }

        // Merge identical pending triggers with TriggerCollector behavior
        if let Some(existing) = self.pending_triggers.iter_mut().find(|pt| {
            pt.source_group_id == source_group_id
                && pt.ability_index == ability_index
                && pt.controller == controller
                && pt.granter == granter
                && pt.copy_link == copy_link
                && same_event_for(&ability, &pt.trigger_context, &trigger_context)
        }) {
            existing.qty += qty;
        } else {
            // The ability remembers the permanent it came from, so that "this creature" in its
            // text still names it when the ability resolves (rule 603.7).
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

    /// Matches a triggered ability's event pattern against a game event.
    pub(crate) fn matches_event_trigger(
        &self,
        ta: &TriggeredAbility,
        source_gid: GroupId,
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
        // "When you unlock this door" is on one half of a Room, and only that door counts
        // (rule 709.5h).
        if let GameEventKind::DoorUnlocked { door, .. } = &event.kind
            && matches!(pattern, EventPattern::UnlocksDoor { fully: false })
        {
            let on_half = self.get_card_def(&source_state.kind).is_some_and(|def| {
                def.faces.get(*door).is_some_and(|f| {
                    f.abilities
                        .iter()
                        .any(|a| matches!(a, mtg_ir::Ability::Triggered(t) if t == ta))
                })
            });
            if !on_half {
                return None;
            }
        }
        self.matches_event_pattern(pattern, source_gid, source_controller, event)
    }

    fn matches_event_pattern(
        &self,
        pattern: &EventPattern,
        source_gid: GroupId,
        source_controller: usize,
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

                // Check filter against the object
                // If moving from battlefield, look back at LKI snapshot
                let snapshot = if *ev_from == ZoneId::Battlefield {
                    self.lki.get(*object).cloned()
                } else {
                    // A card that changed zones is a new object (rule 400.7); the event names
                    // the old one, so follow it to where it landed.
                    let landed = self
                        .lki
                        .moved_to(*object)
                        .filter(|(zone, _)| zone == ev_to)
                        .map(|(_, group)| group)
                        .unwrap_or(*object);
                    self.snapshot_object(landed, *ev_to)
                };

                let snap = snapshot?;

                if !self.snapshot_matches_filter(&snap, filter, source_gid, source_controller) {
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
                if !self.snapshot_matches_filter(snap, filter, source_gid, source_controller) {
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

                // Match filter against the spell on the stack
                if let Some(run) = self.stack.find(spell) {
                    if !self.state_matches_filter(&run.state, filter, source_controller) {
                        return None;
                    }
                } else if let Some(cid) = card_id {
                    let dummy_state = ObjectState::new_card(cid.clone(), PlayerId(ev_caster));
                    if !self.state_matches_filter(&dummy_state, filter, source_controller) {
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
                    if !self.state_matches_filter(&run.state, filter, source_controller) {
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
                if !self.matches_static_ability_filter(g, filter, source_gid, source_controller) {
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
                let GameEventKind::AbilityActivated { source, is_mana } = &event.kind else {
                    return None;
                };
                if *not_mana && *is_mana {
                    return None;
                }
                if let Some(g) = self.battlefield.find(*source) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
                        return None;
                    }
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*source, ZoneId::Battlefield)
                        .map(Box::new),
                    triggering_player: None,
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
                if *alone && self.attacks.len() != 1 {
                    return None;
                }
                if let Some(g) = self.battlefield.find(*attacker) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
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
            EventPattern::AttacksTarget { attacker, target } => {
                let GameEventKind::Attacks {
                    attacker: att,
                    defender_seat,
                } = &event.kind
                else {
                    return None;
                };
                if let Some(g) = self.battlefield.find(*att) {
                    if !self.matches_static_ability_filter(
                        g,
                        attacker,
                        source_gid,
                        source_controller,
                    ) {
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
                } = &event.kind
                else {
                    return None;
                };
                if let Some(g) = self.battlefield.find(*blk) {
                    if !self.matches_static_ability_filter(
                        g,
                        blocker,
                        source_gid,
                        source_controller,
                    ) {
                        return None;
                    }
                }
                if let Some(att_filter) = attacker {
                    if let Some(g) = self.battlefield.find(*att) {
                        if !self.matches_static_ability_filter(
                            g,
                            att_filter,
                            source_gid,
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
                source,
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

                // Check source filter (e.g. Filter::SelfRef)
                if matches!(source, Filter::SelfRef) {
                    if src != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(src) {
                    if !self.matches_static_ability_filter(g, source, source_gid, source_controller)
                    {
                        return None;
                    }
                }

                // Check target filter
                let (damaged_snap, triggering_p) = match tgt {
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
                                        source_gid,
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
                // A permanent that several sources deal combat damage at once is dealt damage
                // once (rule 510.2).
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
                        if matches!(target, Filter::SelfRef) {
                            if gid != source_gid {
                                return None;
                            }
                        } else if let Some(g) = self.battlefield.find(gid) {
                            if !self.matches_static_ability_filter(
                                g,
                                target,
                                source_gid,
                                source_controller,
                            ) {
                                return None;
                            }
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
                        TargetChoice::Object(_) => None,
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
            EventPattern::Discards { player } => {
                let GameEventKind::Discard { player: p, card } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                Some(TriggerContext {
                    triggering_object: card
                        .and_then(|gid| self.snapshot_object(gid, ZoneId::Graveyard(*p)))
                        .map(Box::new),
                    triggering_player: Some(*p),
                    amount: Some(event.qty.clone()),
                    damaged_object: None,
                })
            }
            EventPattern::BecomesTapped { filter } => {
                let GameEventKind::BecomesTapped { object } = &event.kind else {
                    return None;
                };
                if matches!(filter, Filter::SelfRef) {
                    if *object != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*object) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
                        return None;
                    }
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
            EventPattern::BecomesUntapped { filter } => {
                let GameEventKind::BecomesUntapped { object } = &event.kind else {
                    return None;
                };
                if matches!(filter, Filter::SelfRef) {
                    if *object != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*object) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
                        return None;
                    }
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
                    // Fewer than N counters before and N or more after (rule 122.7).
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
                if matches!(filter, Filter::SelfRef) {
                    if *object != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*object) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
                        return None;
                    }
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
            EventPattern::CounterRemoved { filter, counter } => {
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
                if matches!(filter, Filter::SelfRef) {
                    if *object != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*object) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
                        return None;
                    }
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
            EventPattern::TokenCreated { filter, player } => {
                let (obj, p) = match &event.kind {
                    GameEventKind::TokenCreated { object, player } => (*object, *player),
                    _ => return None,
                };
                if !self.matches_player_filter(player, source_controller, p) {
                    return None;
                }
                if let Some(g) = self.battlefield.find(obj) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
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
                if !self.snapshot_matches_filter(&snap, filter, source_gid, source_controller) {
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
                if matches!(target, Filter::SelfRef) {
                    if *tgt != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*tgt) {
                    if !self.matches_static_ability_filter(g, target, source_gid, source_controller)
                    {
                        return None;
                    }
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
                                source_gid,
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
                if matches!(attacker, Filter::SelfRef) {
                    if *att != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*att) {
                    if !self.matches_static_ability_filter(
                        g,
                        attacker,
                        source_gid,
                        source_controller,
                    ) {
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
            EventPattern::CounterSpell { target } => {
                let GameEventKind::CounterSpell { spell } = &event.kind else {
                    return None;
                };
                if let Some(g) = self.stack.find(*spell) {
                    if !self.matches_static_ability_filter(g, target, source_gid, source_controller)
                    {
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
            EventPattern::Transforms { filter } => {
                let GameEventKind::Transforms { object } = &event.kind else {
                    return None;
                };
                if matches!(filter, Filter::SelfRef) {
                    if *object != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*object) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
                        return None;
                    }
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
                if *object != source_gid || level.is_some_and(|n| n != *reached) {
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
                if object != source_gid {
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
                if matches!(filter, Filter::SelfRef) {
                    if *object != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*object) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
                        return None;
                    }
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
                if matches!(filter, Filter::SelfRef) {
                    if *object != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*object) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
                        return None;
                    }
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
                if matches!(attachment, Filter::SelfRef) {
                    if *att != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*att) {
                    if !self.matches_static_ability_filter(
                        g,
                        attachment,
                        source_gid,
                        source_controller,
                    ) {
                        return None;
                    }
                }
                if let Some(tgt_f) = target {
                    if let Some(tgt_id) = tgt {
                        if let Some(g) = self.battlefield.find(*tgt_id) {
                            if !self.matches_static_ability_filter(
                                g,
                                tgt_f,
                                source_gid,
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
                // An attachment that leaves the battlefield becomes unattached too (rule 701.3d).
                let (att, host) = match &event.kind {
                    GameEventKind::Unattached { attachment, from } => (attachment, *from),
                    GameEventKind::ZoneChange {
                        object,
                        from: ZoneId::Battlefield,
                        ..
                    } => (object, self.lki.get(*object)?.state.attached_to?),
                    _ => return None,
                };
                if matches!(attachment, Filter::SelfRef) {
                    if *att != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*att) {
                    if !self.matches_static_ability_filter(
                        g,
                        attachment,
                        source_gid,
                        source_controller,
                    ) {
                        return None;
                    }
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
                if matches!(filter, Filter::SelfRef) {
                    if *object != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*object)
                    && !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                {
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
                if matches!(saga, Filter::SelfRef) {
                    if *s != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*s) {
                    if !self.matches_static_ability_filter(g, saga, source_gid, source_controller) {
                        return None;
                    }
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
                if matches!(filter, Filter::SelfRef) {
                    if *battle != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*battle) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
                        return None;
                    }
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
                if matches!(filter, Filter::SelfRef) {
                    if *object != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*object) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
                        return None;
                    }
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
            EventPattern::Cycle { player, filter } => {
                let GameEventKind::Cycle { player: p, card } = &event.kind else {
                    return None;
                };
                if !self.matches_player_filter(player, source_controller, *p) {
                    return None;
                }
                if let Some(snap) = self.snapshot_object(*card, ZoneId::Graveyard(*p)) {
                    if !self.snapshot_matches_filter(&snap, filter, source_gid, source_controller) {
                        return None;
                    }
                }
                Some(TriggerContext {
                    triggering_object: self
                        .snapshot_object(*card, ZoneId::Graveyard(*p))
                        .map(Box::new),
                    triggering_player: Some(*p),
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Crew { vehicle } => {
                let GameEventKind::Crew { vehicle: v } = &event.kind else {
                    return None;
                };
                if matches!(vehicle, Filter::SelfRef) {
                    if *v != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*v) {
                    if !self.matches_static_ability_filter(
                        g,
                        vehicle,
                        source_gid,
                        source_controller,
                    ) {
                        return None;
                    }
                }
                Some(TriggerContext {
                    triggering_object: self.snapshot_object(*v, ZoneId::Battlefield).map(Box::new),
                    triggering_player: None,
                    amount: Some(Qty::ONE),
                    damaged_object: None,
                })
            }
            EventPattern::Equip { equipment } => {
                let GameEventKind::Equip { equipment: eq } = &event.kind else {
                    return None;
                };
                if matches!(equipment, Filter::SelfRef) {
                    if *eq != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*eq) {
                    if !self.matches_static_ability_filter(
                        g,
                        equipment,
                        source_gid,
                        source_controller,
                    ) {
                        return None;
                    }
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
                if matches!(filter, Filter::SelfRef) {
                    if *object != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*object) {
                    if !self.matches_static_ability_filter(g, filter, source_gid, source_controller)
                    {
                        return None;
                    }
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
            EventPattern::BecomesBlocked {
                attacker,
                blocker,
                count,
            } => {
                let GameEventKind::BecomesBlocked {
                    attacker: att,
                    blocker: blk,
                    first,
                    blockers: blocker_total,
                } = &event.kind
                else {
                    return None;
                };
                // Rule 509.3c: without a named blocker, once for the attacker; with one (rule
                // 509.3d), once for each creature that blocks it.
                if blocker.is_none() != *first {
                    return None;
                }
                // Rule 509.3e: a count of blockers is read from the declaration (the quantity
                // of the first event).
                if let Some(c) = count {
                    let n = i64::from(*blocker_total);
                    if n < i64::from(c.min) || c.max.is_some_and(|m| n > i64::from(m)) {
                        return None;
                    }
                }
                if matches!(attacker, Filter::SelfRef) {
                    if *att != source_gid {
                        return None;
                    }
                } else if let Some(g) = self.battlefield.find(*att) {
                    if !self.matches_static_ability_filter(
                        g,
                        attacker,
                        source_gid,
                        source_controller,
                    ) {
                        return None;
                    }
                }
                if let Some(blocker_filter) = blocker {
                    if let Some(g) = self.battlefield.find(*blk) {
                        if !self.matches_static_ability_filter(
                            g,
                            blocker_filter,
                            source_gid,
                            source_controller,
                        ) {
                            return None;
                        }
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
            EventPattern::AnyOf(patterns) => patterns
                .iter()
                .find_map(|p| self.matches_event_pattern(p, source_gid, source_controller, event)),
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
            EventPattern::RollsToVisit { player, lit } => {
                let GameEventKind::RollsToVisit { player: p, result } = &event.kind else {
                    return None;
                };
                // A visit ability triggers only when the result is one of its lit-up numbers
                // (rule 718.5).
                if !lit.is_empty() && !lit.contains(result) {
                    return None;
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
                if !self.snapshot_matches_filter(&snap, filter, source_gid, source_controller) {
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

    /// Matches a `PlayerFilter` against a target player seat.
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
        }
    }

    /// Evaluates an intervening "if" or state condition (rule 603.4).
    pub fn evaluate_condition(
        &self,
        cond: &Condition,
        controller: usize,
        ctx: &TriggerContext,
    ) -> bool {
        self.evaluate_condition_from(cond, controller, None, ctx)
    }

    /// Whether a permanent matches the filter of a condition. "Another creature" is judged
    /// against the source of the ability, when it has one.
    fn matches_condition_filter(
        &self,
        group: &Group,
        filter: &Filter,
        controller: usize,
        source: Option<GroupId>,
    ) -> bool {
        match source {
            Some(src) => self.matches_static_ability_filter(group, filter, src, controller),
            None => self.matches_filter_static(group, filter, controller),
        }
    }

    /// Evaluates a condition for an ability whose source is `source`, so that "it has a
    /// counter on it" can look at that source.
    pub fn evaluate_condition_from(
        &self,
        cond: &Condition,
        controller: usize,
        source: Option<GroupId>,
        ctx: &TriggerContext,
    ) -> bool {
        match cond {
            Condition::YourTurn => self.active_player == controller,
            Condition::TargetsMatch(_) => true,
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
                        && self.matches_condition_filter(g, filter, controller, source)
                })
            }
            Condition::ControlCount { filter, cmp, count } => {
                let opponents = names_opponent(filter);
                let mut total = 0i64;
                for g in &self.battlefield.groups {
                    if (g.state.controller.0 == controller) != opponents
                        && self.matches_condition_filter(g, filter, controller, source)
                    {
                        if let Some(n) = g.qty.to_i64() {
                            total += n;
                        }
                    }
                }
                let rhs_val = self.eval_simple_value(count, controller, ctx);
                cmp.compare_i64(total, rhs_val)
            }
            Condition::Compare { lhs, cmp, rhs } => {
                let l_val = self.eval_simple_value(lhs, controller, ctx);
                let r_val = self.eval_simple_value(rhs, controller, ctx);
                cmp.compare_i64(l_val, r_val)
            }
            Condition::Not(inner) => !self.evaluate_condition_from(inner, controller, source, ctx),
            Condition::LifeTotal { player, cmp, value } => {
                let seat = match player {
                    PlayerRef::You => Some(controller),
                    PlayerRef::TriggeringPlayer | PlayerRef::DefendingPlayer(_) => {
                        ctx.triggering_player
                    }
                    _ => None,
                };
                let wanted = self.eval_simple_value(value, controller, ctx);
                seat.and_then(|s| self.players.get(s))
                    .is_some_and(|p| cmp.compare_i64(p.life.to_i64().unwrap_or(0), wanted))
            }
            Condition::Solved => source
                .and_then(|id| self.battlefield.find(id))
                .is_some_and(|g| g.state.solved),
            Condition::All(all) => all
                .iter()
                .all(|c| self.evaluate_condition_from(c, controller, source, ctx)),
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
            Condition::WasKicked => self.source_was_kicked(source),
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
                let Some(stack_gid) = source else {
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
                    self.turn_events.1.iter().any(|ev| {
                        self.matches_event_pattern(branch, ab.source_group_id, controller, ev)
                            .is_some()
                    })
                })
            }
            Condition::ChoseWord(word) => source.is_some_and(|id| {
                self.battlefield
                    .find(id)
                    .map(|g| &g.state)
                    .or_else(|| self.lki.get(id).map(|s| &s.state))
                    .is_some_and(|state| self.chose_word(state, word))
            }),
            Condition::CanMeldWith { partner } => {
                source.is_some_and(|id| self.meld_partner(controller, id, partner).is_some())
            }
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
                let Some(stack_gid) = source else {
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

    fn eval_simple_value(&self, val: &Value, controller: usize, ctx: &TriggerContext) -> i64 {
        match val {
            Value::Fixed(q) => q.to_i64().unwrap_or(0),
            Value::EventAmount => ctx.amount.as_ref().and_then(|q| q.to_i64()).unwrap_or(0),
            Value::X => 0,
            Value::CountMatching(filter) => {
                let mut count = 0i64;
                for g in &self.battlefield.groups {
                    if self.matches_filter_static(g, filter, controller) {
                        if let Some(n) = g.qty.to_i64() {
                            count += n;
                        }
                    }
                }
                count
            }
            Value::Sum(a, b) => {
                self.eval_simple_value(a, controller, ctx)
                    + self.eval_simple_value(b, controller, ctx)
            }
            Value::Product(a, b) => {
                self.eval_simple_value(a, controller, ctx)
                    * self.eval_simple_value(b, controller, ctx)
            }
            Value::Difference(a, b) => {
                self.eval_simple_value(a, controller, ctx)
                    - self.eval_simple_value(b, controller, ctx)
            }
            Value::Property { .. }
            | Value::Count(_)
            | Value::OtherSpellsCastThisTurn
            | Value::CreaturesAttackedThisTurn
            | Value::GreatestPower(_)
            | Value::ChosenAmount
            | Value::CardsDrawnThisTurn(_)
            | Value::DieResult
            | Value::StoredDieSum
            | Value::ExcessDamage
            | Value::StickerStat(_)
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

    /// The types a permanent has now, from layer 4 (rule 613.1d), for last known information.
    pub fn types_in_play(&self, id: GroupId) -> Option<crate::zone::SnapshotTypes> {
        let group = self.battlefield.find(id)?;
        Some(self.snapshot_types(id, &group.state, self.compute_characteristics(group)))
    }

    /// What last known information keeps of the characteristics of a permanent.
    pub(crate) fn snapshot_types(
        &self,
        id: GroupId,
        state: &ObjectState,
        chars: crate::continuous::ComputedCharacteristics,
    ) -> crate::zone::SnapshotTypes {
        crate::zone::SnapshotTypes {
            modified: state.has_counters() || chars.modified_by_attachment,
            card_types: chars.card_types,
            supertypes: chars.supertypes,
            subtypes: chars.subtypes,
            colors: chars.colors,
            power: chars.power,
            toughness: chars.toughness,
            attachments: self
                .battlefield
                .groups
                .iter()
                .filter(|g| g.state.attached_to == Some(id))
                .map(|g| g.id)
                .collect(),
        }
    }

    /// Whether the object had a type when its snapshot was taken: the type in play when the
    /// snapshot has them, otherwise the type on the card (rule 613.1d).
    pub fn snapshot_has_type(&self, snapshot: &ObjectSnapshot, card_type: CardType) -> bool {
        match &snapshot.types {
            Some(types) => types.card_types.contains(&card_type),
            None => self
                .get_card_def(&snapshot.state.kind)
                .is_some_and(|d| d.seen_face(&snapshot.state).card_types.contains(&card_type)),
        }
    }

    /// Records the last known information of a permanent that is about to leave, including the
    /// types it has in play.
    pub fn record_battlefield_lki(&mut self, id: GroupId, mut state: ObjectState) {
        let types = self.types_in_play(id);
        if let Some(group) = self.battlefield.find(id) {
            state.controller = PlayerId(self.effective_controller(group));
        }
        self.lki
            .record_with_types(id, state, ZoneId::Battlefield, types);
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

    /// Tests if a snapshot matches a filter.
    pub fn snapshot_matches_filter(
        &self,
        snapshot: &ObjectSnapshot,
        filter: &Filter,
        source_gid: GroupId,
        source_controller: usize,
    ) -> bool {
        match filter {
            Filter::SelfRef => snapshot.old_group_id == source_gid,
            Filter::AttachedToSelf => {
                // The source may have left the battlefield together with the object.
                let source_attached = self
                    .battlefield
                    .find(source_gid)
                    .map(|g| g.state.attached_to)
                    .or_else(|| self.lki.get(source_gid).map(|s| s.state.attached_to))
                    .flatten();
                // An Equipment stays on the battlefield and is unattached by now, so the object
                // itself remembers what was attached to it (rule 603.10a).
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
            Filter::And(parts) => parts
                .iter()
                .all(|f| self.snapshot_matches_filter(snapshot, f, source_gid, source_controller)),
            Filter::Or(parts) => parts
                .iter()
                .any(|f| self.snapshot_matches_filter(snapshot, f, source_gid, source_controller)),
            Filter::Not(inner) => {
                !self.snapshot_matches_filter(snapshot, inner, source_gid, source_controller)
            }
            Filter::CreatedWithSource => snapshot.state.put_with == Some(source_gid),
            Filter::ChosenColor => {
                match self
                    .battlefield
                    .find(source_gid)
                    .and_then(|g| g.state.chosen.as_ref())
                {
                    Some(mtg_ir::ChosenValue::Color { color: c }) => self.snapshot_matches_filter(
                        snapshot,
                        &Filter::Color(*c),
                        source_gid,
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
            // The power and toughness the object had in play, after every layer (rule 611.3c).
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
            Filter::PropertyCompare { .. }
            | Filter::DealtDamageThisTurn
            | Filter::Stickered
            | Filter::SameNameAsSelf
            | Filter::DifferentNameThanSelf
            | Filter::ControlledByPlayer(_)
            | Filter::OwnedByPlayer(_)
            | Filter::Token
            | Filter::Commander
            | Filter::FaceDown
            | Filter::ActivatedThisTurn => {
                self.state_matches_filter(&snapshot.state, filter, source_controller)
            }
            Filter::Modified => snapshot.types.as_ref().is_some_and(|t| t.modified),
            // An object that was in play is judged by the types it had there (rule 613.1d).
            leaf => match &snapshot.types {
                Some(types) => leaf.matches_static(
                    &types.card_types,
                    &types.supertypes,
                    &types.subtypes,
                    &types.colors,
                    snapshot.state.tapped,
                    snapshot.state.controller.0 == source_controller,
                ),
                None => self.state_matches_filter(&snapshot.state, filter, source_controller),
            },
        }
    }

    /// The name of the source of a waiting trigger.
    pub(crate) fn pending_trigger_source_name(&self, pt: &PendingTrigger) -> String {
        if let Some(name) = Self::inherent_source_name(pt.source_group_id) {
            return name.to_string();
        }
        pt.source_card_id
            .as_deref()
            .map(|id| self.card_name(id))
            .unwrap_or_else(|| self.group_name(pt.source_group_id))
    }

    /// The text of a waiting trigger's own ability: the rules text line of the card face the
    /// ability came from, or a short description when it has no printed text (a granted or
    /// delayed trigger).
    pub(crate) fn pending_trigger_text(&self, pt: &PendingTrigger) -> String {
        let source = pt
            .source_snapshot
            .as_ref()
            .and_then(|snap| self.get_card_def(&snap.state.kind))
            .or_else(|| {
                pt.source_card_id
                    .as_deref()
                    .and_then(|id| self.catalog.get(id))
            });
        let wanted = mtg_ir::Ability::Triggered(pt.ability.clone());
        self.ability_rules_text(source, &wanted)
            .unwrap_or_else(|| crate::ability_text::describe_ability(&wanted))
    }

    /// Puts all waiting pending triggers on the stack in APNAP order (rule 603.3b).
    /// If an active/next player has 2+ distinct trigger groups, requests `DecisionRequest::OrderTriggers`.
    pub fn process_pending_triggers_apnap(&mut self) -> Option<DecisionRequest> {
        self.pending_triggers
            .retain(|pt| !self.players[pt.controller].lost);
        if self.pending_triggers.is_empty() {
            self.release_pins();
            return None;
        }

        let player_count = self.players.len();

        // APNAP order: start from active_player, then (active + 1)%N ...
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

            // One ability that triggered for several objects goes on the stack without a question.
            let origin = |idx: usize| {
                let trigger = &self.pending_triggers[idx];
                (trigger.source_group_id, &trigger.ability)
            };
            let need_ordering = indices.iter().any(|&idx| origin(idx) != origin(indices[0]))
                && !indices
                    .iter()
                    .all(|&idx| self.pending_triggers[idx].ordered);

            if need_ordering {
                // Group into distinct trigger sources / abilities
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

                // Request player choice for ordering
                let req = DecisionRequest::OrderTriggers {
                    seat,
                    groups: distinct_groups,
                };
                self.pending_request = Some(req.clone());
                return Some(req);
            }

            let pt_idx = indices[0];
            let pt = self.pending_triggers.remove(pt_idx);

            // Rule 700.2b: the modes of a modal triggered ability are chosen as it goes on the stack.
            if pt
                .ability
                .effects
                .iter()
                .any(|e| matches!(e, Effect::Modal(_)))
            {
                return self.begin_modal_trigger(pt);
            }

            // Mana triggers (rule 605.1b): resolve immediately without using the stack
            let is_mana_trigger = pt.ability.effects.iter().all(|e| e.added_mana().is_some());
            if is_mana_trigger && pt.ability.effects.iter().all(|e| e.target_spec().is_none()) {
                let mut ctx = crate::resolution::ResolutionContext::new(pt.source_group_id, vec![]);
                ctx.trigger_context = Some(pt.trigger_context);
                for eff in &pt.ability.effects {
                    self.execute_effect(eff, pt.controller, &mut ctx);
                }
                return self.process_pending_triggers_apnap();
            }

            // Rule 603.3d: check legal targets.
            let mut target_specs = Vec::new();
            for eff in &pt.ability.effects {
                if let Some(ts) = eff.target_spec() {
                    target_specs.push(ts.clone());
                }
            }

            let choosable =
                self.targets_choosable(pt.controller, Some(pt.source_group_id), &target_specs);
            let target_specs = self.expand_target_slots(pt.controller, target_specs);
            if target_specs.is_empty() {
                self.put_triggered_ability_on_stack_with_targets(pt, Vec::new());
                return self.process_pending_triggers_apnap();
            }

            let mut legal_choices = Vec::new();
            let mut no_legal = false;
            for spec in &target_specs {
                let choices = self.get_legal_target_choices_from(
                    pt.controller,
                    &spec.filter,
                    Some(pt.source_group_id),
                );
                if choices.is_empty() {
                    no_legal = true;
                    break;
                }
                legal_choices.push(choices);
            }

            if no_legal || !choosable {
                // Rule 603.3d: no legal target, ability is removed from stack
                return self.process_pending_triggers_apnap();
            }

            // Auto-pick only when there is exactly one legal choice and the ability is not optional
            let opponent_picks = target_specs
                .iter()
                .any(|s| s.chooser != mtg_ir::target::TargetChooser::Controller);
            if !opponent_picks && !pt.ability.optional && legal_choices.iter().all(|c| c.len() == 1)
            {
                let chosen_targets: Vec<TargetChoice> =
                    legal_choices.into_iter().map(|c| c[0]).collect();
                self.put_triggered_ability_on_stack_with_targets(pt, chosen_targets);
                return self.process_pending_triggers_apnap();
            }

            // Otherwise, controller must choose targets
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

    /// Puts a single triggered ability onto the stack with chosen targets (rules 603.3, 603.3d, 605.1b).
    pub fn put_triggered_ability_on_stack_with_targets(
        &mut self,
        pt: PendingTrigger,
        chosen_targets: Vec<TargetChoice>,
    ) {
        // Mana triggers (rule 605.1b): resolve immediately without using the stack
        let is_mana_trigger = pt.ability.effects.iter().all(|e| e.added_mana().is_some());
        if is_mana_trigger && pt.ability.effects.iter().all(|e| e.target_spec().is_none()) {
            let mut ctx = crate::resolution::ResolutionContext::new(pt.source_group_id, vec![]);
            ctx.trigger_context = Some(pt.trigger_context);
            for eff in &pt.ability.effects {
                self.execute_effect(eff, pt.controller, &mut ctx);
            }
            return;
        }

        // An enters trigger uses the X that the spell had, though the permanent itself has an X
        // of 0 (rule 107.3m).
        let enters_x = matches!(
            &pt.ability.trigger,
            mtg_ir::trigger::Trigger::Event {
                event: mtg_ir::trigger::EventPattern::ZoneChange {
                    to: Some(mtg_ir::zone::ZoneKind::Battlefield),
                    ..
                },
                ..
            }
        )
        .then(|| {
            pt.source_snapshot
                .as_ref()
                .and_then(|s| s.state.x_value.clone())
        })
        .flatten();
        // The object a granted trigger names is fixed as it goes on the stack (rule 201.5a).
        let granter = self.bind_granter(pt.granter, &pt.ability);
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
            effects: pt.ability.effects,
            trigger_context: Some(pt.trigger_context),
            granter,
            copy_link: pt.copy_link,
        };

        let mut stack_state = ObjectState::new_ability(ab_on_stack, PlayerId(pt.controller));
        self.note_crime_if_committed(pt.controller, &chosen_targets);
        stack_state.targets = chosen_targets;

        let trigger_name = self.object_name(&stack_state);
        self.log_events.push(crate::game::LogEvent::Note(format!(
            "{trigger_name} triggers"
        )));
        let new_gid = self.gen_group_id();
        self.stack
            .push_top(Group::new(new_gid, pt.qty, stack_state));
        self.hold_acted_on(new_gid);
        self.trigger_ward(new_gid);
        self.stack_just_resolved = false;
        self.consecutive_passes = 0;
        // Triggers go on the stack as a player would receive priority, and that player still
        // receives it afterwards (rule 117.5).
        if self.priority_player.is_none() {
            self.priority_player = Some(self.active_player);
        }
    }

    /// Puts a single triggered ability onto the stack (rules 603.3, 603.3d, 605.1b).
    pub fn put_triggered_ability_on_stack(&mut self, pt: PendingTrigger) {
        let mut target_specs = Vec::new();
        for eff in &pt.ability.effects {
            if let Some(ts) = eff.target_spec() {
                target_specs.push(ts.clone());
            }
        }
        let mut chosen_targets = Vec::new();
        if !target_specs.is_empty() {
            for spec in &target_specs {
                let choices = self.get_legal_target_choices_from(
                    pt.controller,
                    &spec.filter,
                    Some(pt.source_group_id),
                );
                if choices.is_empty() {
                    return;
                }
                chosen_targets.push(choices[0]);
            }
        }
        self.put_triggered_ability_on_stack_with_targets(pt, chosen_targets);
    }
}

/// Whether a filter is about the opponents' permanents, as in "an opponent controls no basic
/// lands". A control count then looks at them instead of at the player's own permanents.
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

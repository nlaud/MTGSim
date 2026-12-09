//! Abilities of identical permanents that share one counted pile.
//!
//! Each permanent of a pile triggers on its own (rule 603.2c), and the abilities wait on the
//! stack as one run with a count. An ability that acts on "this creature" or on "it" means one
//! object of the pile. This module keeps the two together:
//!
//! - It counts how often a pile triggers for an event.
//! - A pile that an ability on the stack acts on does not merge with other permanents.
//! - When some permanents leave the pile, their share of the waiting abilities goes with them.
//! - A run that acts on every permanent of the pile in the same way resolves in one step.
//!   Otherwise, one permanent leaves the pile and the ability acts on that one.

use crate::events::{CombatDamageTarget, GameEvent, GameEventKind, TriggerContext};
use crate::game::Game;
use crate::layers::ANOTHER_OF_PILE;
use crate::object::{AbilityOnStack, Group, GroupId, ObjectKind, ObjectState, TargetChoice};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::triggers::PendingTrigger;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::effect::Effect;
use mtg_ir::trigger::{EventPattern, Trigger, TriggeredAbility};

/// Whether the effects name the object that has the ability, or do something to it.
///
/// These checks read the debug form, so that they hold for every IR node that can hold such a
/// reference, including ones added later. A false match only splits a pile for a while.
fn names_source(effects: &[Effect]) -> bool {
    let text = format!("{effects:?}");
    ["Source", "SelfRef", "Attach", "Unattach"]
        .iter()
        .any(|word| text.contains(word))
}

/// Whether the effects name the object that triggered the ability.
fn names_triggering_object(effects: &[Effect]) -> bool {
    let text = format!("{effects:?}");
    text.matches("Triggering").count() > text.matches("TriggeringPlayer").count()
}

/// Whether the ability reads anything from the event that triggered it.
fn reads_event(ability: &TriggeredAbility) -> bool {
    let text = format!("{:?}{:?}", ability.effects, ability.intervening_if);
    ["Triggering", "EventAmount", "DefendingPlayer"]
        .iter()
        .any(|word| text.contains(word))
}

/// Whether two triggers of the same ability can wait as one with a count.
pub(crate) fn same_event_for(
    ability: &TriggeredAbility,
    a: &TriggerContext,
    b: &TriggerContext,
) -> bool {
    a == b || !reads_event(ability)
}

/// A "one or more" ability that events at the same time trigger once: its source, its index and
/// the player who was dealt damage, because it triggers for each such player.
pub(crate) type OnceKey = (GroupId, usize, Option<usize>);

/// The key of an ability that all the objects of several events at the same time trigger once.
/// None for an ability that each of them triggers.
pub(crate) fn once_key(
    ability: &TriggeredAbility,
    source: GroupId,
    index: usize,
    event: &GameEvent,
) -> Option<OnceKey> {
    let damaged = match &event.kind {
        GameEventKind::Damage {
            target: TargetChoice::Player(player),
            ..
        } => Some(player.0),
        GameEventKind::CombatDamage(damage) => match damage.target {
            CombatDamageTarget::Player(seat) => Some(seat),
            CombatDamageTarget::Group(_) => None,
        },
        _ => None,
    };
    is_one_or_more(ability).then_some((source, index, damaged))
}

/// Whether the trigger condition happens once however many objects are in the event.
fn is_one_or_more(ability: &TriggeredAbility) -> bool {
    matches!(
        ability.trigger,
        Trigger::Event {
            one_or_more: true,
            ..
        }
    )
}

fn snapshot_of(
    snapshot: &mut Option<Box<ObjectSnapshot>>,
    from: GroupId,
) -> Option<&mut ObjectSnapshot> {
    snapshot.as_deref_mut().filter(|s| s.old_group_id == from)
}

/// The parts of an ability that tell which objects it belongs to and is about.
struct Names<'a> {
    source: &'a mut GroupId,
    source_snapshot: &'a mut Option<Box<ObjectSnapshot>>,
    context: Option<&'a mut TriggerContext>,
}

impl Names<'_> {
    /// Makes the ability mean the object `to` where it meant `from`.
    fn replace(self, from: GroupId, to: GroupId) {
        if *self.source == from {
            *self.source = to;
        }
        if let Some(snapshot) = snapshot_of(self.source_snapshot, from) {
            snapshot.old_group_id = to;
        }
        if let Some(context) = self.context {
            for snapshot in [&mut context.triggering_object, &mut context.damaged_object] {
                if let Some(snapshot) = snapshot_of(snapshot, from) {
                    snapshot.old_group_id = to;
                }
            }
        }
    }
}

fn rename_stack_ability(state: &mut ObjectState, from: GroupId, to: GroupId) {
    if let ObjectKind::Ability(ability) = &mut state.kind {
        Names {
            source: &mut ability.source_group_id,
            source_snapshot: &mut ability.source_snapshot,
            context: ability.trigger_context.as_mut(),
        }
        .replace(from, to);
    }
}

/// The objects that an ability acts on as one object each.
fn acted_on(
    effects: &[Effect],
    source: GroupId,
    source_snapshot: Option<&ObjectSnapshot>,
    context: Option<&TriggerContext>,
) -> Vec<GroupId> {
    let mut ids = Vec::new();
    if names_source(effects) {
        ids.push(source_snapshot.map_or(source, |s| s.old_group_id));
    }
    if let Some(object) = context.and_then(|c| c.triggering_object.as_deref())
        && !ids.contains(&object.old_group_id)
        && names_triggering_object(effects)
    {
        ids.push(object.old_group_id);
    }
    ids
}

/// Whether an ability comes from an object or was triggered by it. This is quick to answer, so it
/// goes before the question whether the ability acts on the object.
fn knows(
    source: GroupId,
    source_snapshot: Option<&ObjectSnapshot>,
    context: Option<&TriggerContext>,
    object: GroupId,
) -> bool {
    source == object
        || source_snapshot.is_some_and(|s| s.old_group_id == object)
        || context
            .and_then(|c| c.triggering_object.as_deref())
            .is_some_and(|s| s.old_group_id == object)
}

fn acted_on_by_stack_ability(ability: &AbilityOnStack) -> Vec<GroupId> {
    acted_on(
        &ability.effects,
        ability.source_group_id,
        ability.source_snapshot.as_deref(),
        ability.trigger_context.as_ref(),
    )
}

fn acted_on_by_pending(trigger: &PendingTrigger) -> Vec<GroupId> {
    acted_on(
        &trigger.ability.effects,
        trigger.source_group_id,
        trigger.source_snapshot.as_deref(),
        Some(&trigger.trigger_context),
    )
}

/// The abilities that go with `moved` of the `before` permanents of a pile. Each permanent of
/// the pile has the same number of them.
fn share(abilities: &Qty, moved: &Qty, before: &Qty) -> Qty {
    let each = abilities.div_whole(before).unwrap_or(Qty::ZERO);
    &each * moved
}

impl ResolutionContext {
    /// How often the effects happen to each object of `group`: once for each ability that
    /// resolves, spread over the pile when the abilities act on all of it.
    pub(crate) fn times_on(&self, group: GroupId) -> Qty {
        match &self.whole_pile {
            Some((pile, qty)) if *pile == group => {
                self.batch_qty.div_whole(qty).unwrap_or(Qty::ONE)
            }
            _ => self.batch_qty.clone(),
        }
    }

    /// How many objects of `group` the abilities that resolve mean by "this" or "it".
    pub(crate) fn meant_objects(&self, group: GroupId) -> Qty {
        match &self.whole_pile {
            Some((pile, qty)) if *pile == group => qty.clone(),
            _ => Qty::ONE,
        }
    }
}

impl Game {
    /// How often a triggered ability of a pile of `pile` permanents triggers for an event, with
    /// what the ability knows about the event (rule 603.2c).
    ///
    /// "This creature" in the trigger condition is one permanent of the pile, and the rest of
    /// the pile are "another creature" to it.
    pub(crate) fn pile_event_triggers(
        &self,
        ability: &TriggeredAbility,
        source: GroupId,
        pile: &Qty,
        controller: usize,
        state: &ObjectState,
        event: &GameEvent,
    ) -> Option<(TriggerContext, Qty)> {
        let matches =
            |source| self.matches_event_trigger(ability, source, controller, state, event);
        let for_itself = matches(source);
        let Trigger::Event { event: pattern, .. } = &ability.trigger else {
            return None;
        };
        let always_itself = matches!(
            pattern,
            EventPattern::ClassLevelUp { .. } | EventPattern::UnlocksDoor { .. }
        );
        let (context, sources) = if always_itself || *pile <= Qty::ONE {
            (for_itself?, Qty::ONE)
        } else if format!("{pattern:?}").contains("SelfRef") {
            let others = pile - &Qty::ONE;
            match (for_itself, matches(ANOTHER_OF_PILE)) {
                (Some(context), Some(_)) => (context, pile.clone()),
                (Some(context), None) => (context, Qty::ONE),
                (None, Some(context)) => (context, others),
                (None, None) => return None,
            }
        } else {
            (for_itself?, pile.clone())
        };
        let qty = if is_one_or_more(ability) {
            sources
        } else if ability.limit.is_some_and(|l| l.is_once_each_turn()) {
            (&sources * &event.qty).min(pile.clone())
        } else {
            &sources * &event.qty
        };
        Some((context, qty))
    }

    /// Keeps the permanents that a new ability on the stack acts on apart from others that are
    /// or become equal to them, until the stack is empty.
    pub(crate) fn hold_acted_on(&mut self, stack_id: GroupId) {
        let Some(ObjectKind::Ability(ability)) = self.stack.find(stack_id).map(|r| &r.state.kind)
        else {
            return;
        };
        for id in acted_on_by_stack_ability(ability) {
            if let Some(group) = self.battlefield.find_mut(id) {
                group.pinned = true;
            }
        }
    }

    /// Moves the abilities that wait for `moved` permanents, which leave the pile `from` of
    /// `before` permanents for the group `to`.
    pub(crate) fn move_waiting_abilities(
        &mut self,
        from: GroupId,
        to: GroupId,
        moved: &Qty,
        before: &Qty,
    ) {
        let mut index = 0;
        while index < self.stack.runs.len() {
            let run = &self.stack.runs[index];
            if let ObjectKind::Ability(ability) = &run.state.kind
                && knows(
                    ability.source_group_id,
                    ability.source_snapshot.as_deref(),
                    ability.trigger_context.as_ref(),
                    from,
                )
                && acted_on_by_stack_ability(ability).contains(&from)
            {
                let qty = share(&run.qty, moved, before);
                if qty.is_positive() && self.give_run_to(index, &qty, from, to) {
                    index += 1;
                }
            }
            index += 1;
        }
        let mut index = 0;
        while index < self.pending_triggers.len() {
            let trigger = &self.pending_triggers[index];
            if knows(
                trigger.source_group_id,
                trigger.source_snapshot.as_deref(),
                Some(&trigger.trigger_context),
                from,
            ) && acted_on_by_pending(trigger).contains(&from)
            {
                let qty = share(&trigger.qty, moved, before);
                if qty.is_positive() {
                    let mut given = trigger.clone();
                    Names {
                        source: &mut given.source_group_id,
                        source_snapshot: &mut given.source_snapshot,
                        context: Some(&mut given.trigger_context),
                    }
                    .replace(from, to);
                    if qty == trigger.qty {
                        self.pending_triggers[index] = given;
                    } else {
                        given.qty = qty.clone();
                        self.pending_triggers[index].qty -= &qty;
                        self.pending_triggers.insert(index, given);
                        index += 1;
                    }
                }
            }
            index += 1;
        }
    }

    /// Makes `qty` abilities of a run on the stack mean `to` where they meant `from`. Returns
    /// whether they became a run of their own, which goes above the rest.
    fn give_run_to(&mut self, index: usize, qty: &Qty, from: GroupId, to: GroupId) -> bool {
        if *qty >= self.stack.runs[index].qty {
            rename_stack_ability(&mut self.stack.runs[index].state, from, to);
            return false;
        }
        let id = self.gen_group_id();
        let rest = &mut self.stack.runs[index];
        rest.qty -= qty;
        let mut state = rest.state.clone();
        rename_stack_ability(&mut state, from, to);
        self.stack
            .runs
            .insert(index, Group::new(id, qty.clone(), state));
        true
    }

    /// The piles that the abilities of a run act on one permanent of.
    fn piles_acted_on(&self, run: &Group) -> Vec<(GroupId, Qty)> {
        let ObjectKind::Ability(ability) = &run.state.kind else {
            return Vec::new();
        };
        if !self.battlefield.groups.iter().any(|g| g.qty > Qty::ONE) {
            return Vec::new();
        }
        acted_on_by_stack_ability(ability)
            .into_iter()
            .filter_map(|id| self.battlefield.find(id))
            .filter(|g| g.qty > Qty::ONE)
            .map(|g| (g.id, g.qty.clone()))
            .collect()
    }

    /// Prepares the top of the stack, so that its first run can resolve as a whole. Identical
    /// objects resolve in one step only when that provably equals one step for each of them.
    /// Otherwise one object is split off the run, and the rest waits below it.
    ///
    /// Returns the pile that the run acts on as a whole, if there is one.
    pub(crate) fn prepare_top_of_stack(&mut self) -> Option<(GroupId, Qty)> {
        while let Some(top) = self.stack.runs.first().cloned() {
            let piles = self.piles_acted_on(&top);
            let Some((pile, qty)) = piles.first().cloned() else {
                break;
            };
            let spread = share(&top.qty, &qty, &qty) == top.qty;
            if piles.len() == 1 && spread && crate::batch::can_batch_effects(self, &top) {
                return Some((pile, qty));
            }
            // One permanent of the pile goes on alone, with its own abilities on top.
            let Some(single) = self.pin(ZoneId::Battlefield, pile) else {
                break;
            };
            let still_means_pile = self
                .stack
                .runs
                .first()
                .is_some_and(|run| self.piles_acted_on(run).iter().any(|(id, _)| *id == pile));
            if still_means_pile {
                // Fewer abilities wait than the pile has permanents.
                self.give_run_to(0, &Qty::ONE, pile, single);
            }
        }
        if let Some(top) = self.stack.runs.first().cloned()
            && top.qty > Qty::ONE
            && !crate::batch::can_batch_resolve(self, &top)
        {
            let single_id = self.gen_group_id();
            if let Some(single) = self.stack.split_off(top.id, &Qty::ONE, single_id) {
                self.stack.runs.insert(0, single);
            }
        }
        None
    }
}

use crate::events::{CombatDamageTarget, GameEvent, GameEventKind, TriggerContext};
use crate::game::Game;
use crate::layers::FilterSource;
use crate::object::{AbilityOnStack, Group, GroupId, ObjectKind, ObjectState, TargetChoice};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::triggers::PendingTrigger;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::ability::Ability;
use mtg_ir::effect::{Effect, ExileUntil, LibraryCardDest};
use mtg_ir::mentions::{Variant, mentions};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{Condition, EventPattern, PlayerFilter, Trigger, TriggeredAbility};
use mtg_ir::{EffectDuration, Filter, ObjRef, PlayerRef, Value, ZoneKind};
use std::sync::LazyLock;

static NAMES_SOURCE: LazyLock<Vec<Variant>> = LazyLock::new(|| {
    let any = TargetSpec::single(TargetFilter::AnyTarget);
    vec![
        Variant::of(&ObjRef::Source),
        Variant::of(&Filter::SelfRef),
        Variant::of(&Filter::AttachedToSelf),
        Variant::of(&Filter::CreatedWithSource),
        Variant::of(&Filter::AssimilatedWithSource),
        Variant::of(&Filter::HauntedBySource),
        Variant::of(&Effect::ExileHaunting {
            target: mtg_ir::effect::Affected::Target(any.clone()),
        }),
        Variant::of(&Effect::Attach {
            target: any.clone(),
        }),
        Variant::of(&Effect::BecomeCopy {
            target: any,
            duration: EffectDuration::default(),
            becomers: None,
        }),
        Variant::of(&Effect::Unattach),
        Variant::of(&Effect::ReturnCrafted),
        Variant::of(&Effect::KeywordCounters {
            keyword: mtg_ir::KeywordId::Evolve,
            count: Value::X,
        }),
        Variant::of(&Effect::Backup {
            target: TargetSpec::single(TargetFilter::AnyTarget),
            count: Value::X,
            abilities: Vec::new(),
        }),
        Variant::of(&Effect::Monstrosity { count: Value::X }),
        Variant::of(&Effect::Adapt { count: Value::X }),
        Variant::of(&Effect::SetClassLevel { level: 0 }),
        Variant::of(&Effect::BecomeSolved),
        Variant::of(&Effect::Fabricate { count: Value::X }),
        Variant::of(&Effect::Pair(mtg_ir::keyword::SoulbondPartner::Entering)),
        Variant::of(&Effect::Exploit),
        Variant::of(&Effect::Encode),
        Variant::of(&Effect::Myriad),
        Variant::of(&Effect::AttachToCreatedToken),
        Variant::of(&Effect::PlayExiled { suspended: true }),
        Variant::of(&Effect::SwapWithAuraInHand),
        Variant::of(&LibraryCardDest::ExileFaceDown),
        Variant::of(&Effect::ReturnSource {
            from: ZoneKind::Battlefield,
            to: ZoneKind::Battlefield,
            with_counter: None,
            under_owner: false,
        }),
        Variant::of(&ExileUntil::SourceLeaves),
        Variant::of(&EffectDuration::WhileSourceOnBattlefield),
        Variant::of(&EffectDuration::UntilSourceLeaves),
        Variant::of(&Condition::SourceInZone(ZoneKind::Battlefield)),
        Variant::of(&Condition::SourceNotInZones(Vec::new())),
    ]
});

static MAKES_TOKENS: LazyLock<Vec<Variant>> = LazyLock::new(|| {
    let any = TargetSpec::single(TargetFilter::AnyTarget);
    vec![
        Variant::of(&Effect::CreateToken {
            count: Value::X,
            power: 0,
            toughness: 0,
            colors: Vec::new(),
            subtypes: Vec::new(),
            card_types: Vec::new(),
            keywords: Vec::new(),
            abilities: Vec::new(),
            player: PlayerRef::You,
            name: None,
            supertypes: Vec::new(),
        }),
        Variant::of(&Effect::CreateTokenCopy {
            target: any,
            count: Value::X,
            exceptions: Vec::new(),
            player: PlayerRef::You,
        }),
        Variant::of(&Effect::CreateTokenCopyOfSource {
            count: Value::X,
            exceptions: Vec::new(),
            player: PlayerRef::You,
        }),
        Variant::of(&Effect::CreateTokenCopyOf {
            object: ObjRef::Source,
            count: Value::X,
            exceptions: Vec::new(),
            player: PlayerRef::You,
        }),
    ]
});

static NAMES_TRIGGERING_OBJECT: LazyLock<[Variant; 1]> =
    LazyLock::new(|| [Variant::of(&ObjRef::Triggering)]);

static NAMES_EVENT_AMOUNT: LazyLock<[Variant; 1]> =
    LazyLock::new(|| [Variant::of(&Value::EventAmount)]);

static READS_EVENT: LazyLock<[Variant; 5]> = LazyLock::new(|| {
    [
        Variant::of(&ObjRef::Triggering),
        Variant::of(&PlayerRef::TriggeringPlayer),
        Variant::of(&PlayerFilter::Triggering),
        Variant::of(&Value::EventAmount),
        Variant::of(&PlayerRef::DefendingPlayer(ObjRef::Source)),
    ]
});

static SELF_REF: LazyLock<[Variant; 1]> = LazyLock::new(|| [Variant::of(&Filter::SelfRef)]);

fn names_source(effects: &[Effect]) -> bool {
    mentions(effects, &NAMES_SOURCE) || makes_tokens(effects)
}

fn makes_tokens(effects: &[Effect]) -> bool {
    mentions(effects, &MAKES_TOKENS)
}

fn names_triggering_object(effects: &[Effect]) -> bool {
    mentions(effects, &*NAMES_TRIGGERING_OBJECT)
}

fn mentions_in(ability: &TriggeredAbility, variants: &[Variant]) -> bool {
    mentions(&ability.effects, variants) || mentions(&ability.intervening_if, variants)
}

fn reads_event(ability: &TriggeredAbility) -> bool {
    mentions_in(ability, &*READS_EVENT)
}

pub(crate) fn as_one_of_equal_abilities(state: &ObjectState) -> ObjectState {
    const ANY_OF_THE_PILE: GroupId = GroupId(0);
    let mut state = state.clone();
    if let ObjectKind::Ability(ability) = &mut state.kind {
        if !names_triggering_object(&ability.effects)
            && let Some(object) = ability
                .trigger_context
                .as_mut()
                .and_then(|context| context.triggering_object.as_mut())
        {
            object.old_group_id = ANY_OF_THE_PILE;
        }
        if !names_source(&ability.effects) {
            ability.source_group_id = ANY_OF_THE_PILE;
            if let Some(snapshot) = &mut ability.source_snapshot {
                snapshot.old_group_id = ANY_OF_THE_PILE;
                snapshot.state.activations_this_turn.clear();
            }
        }
        if let Some(snapshot) = &mut ability.source_snapshot {
            snapshot.state.triggers_this_turn.clear();
        }
        if let Some(Ability::Triggered(triggered)) = &ability.ability {
            if !reads_event(triggered) {
                ability.trigger_context = None;
            } else if !mentions_in(triggered, &*NAMES_EVENT_AMOUNT)
                && let Some(context) = &mut ability.trigger_context
            {
                context.amount = None;
            }
        }
    }
    state
}

pub(crate) fn spread_over_members(
    state: &mut ObjectState,
    member_of: impl Fn(GroupId) -> Option<GroupId>,
) {
    let ObjectKind::Ability(ability) = &state.kind else {
        return;
    };
    let triggering = ability
        .trigger_context
        .as_ref()
        .and_then(|context| context.triggering_object.as_deref())
        .map(|object| object.old_group_id);
    let mut piles = vec![ability.source_group_id];
    piles.extend(triggering.filter(|id| *id != ability.source_group_id));
    for pile in piles {
        if let Some(member) = member_of(pile) {
            rename_stack_ability(state, pile, member);
        }
    }
}

pub(crate) fn same_event_for(
    ability: &TriggeredAbility,
    a: &TriggerContext,
    b: &TriggerContext,
) -> bool {
    a == b || !reads_event(ability)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct OnceKey {
    source: GroupId,
    ability_index: usize,
    damaged_player: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WholePile {
    pub group: GroupId,
    pub qty: Qty,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RunHandOff {
    WholeRun,
    SplitOff,
}

pub(crate) fn once_key(
    ability: &TriggeredAbility,
    source: GroupId,
    index: usize,
    event: &GameEvent,
) -> Option<OnceKey> {
    let damaged_player = match &event.kind {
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
    is_one_or_more(ability).then_some(OnceKey {
        source,
        ability_index: index,
        damaged_player,
    })
}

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

struct Names<'a> {
    source: &'a mut GroupId,
    source_snapshot: &'a mut Option<Box<ObjectSnapshot>>,
    context: Option<&'a mut TriggerContext>,
}

impl Names<'_> {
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

fn share(abilities: &Qty, moved: &Qty, before: &Qty) -> Qty {
    let each = abilities.div_whole(before).unwrap_or(Qty::ZERO);
    &each * moved
}

impl ResolutionContext {
    pub(crate) fn times_on(&self, group: GroupId) -> Qty {
        match &self.whole_pile {
            Some(pile) if pile.group == group => {
                self.batch_qty.div_whole(&pile.qty).unwrap_or(Qty::ONE)
            }
            _ => self.batch_qty.clone(),
        }
    }

    pub(crate) fn meant_objects(&self, group: GroupId) -> Qty {
        match &self.whole_pile {
            Some(pile) if pile.group == group => pile.qty.clone(),
            _ => Qty::ONE,
        }
    }
}

impl Game {
    pub(crate) fn pile_event_triggers(
        &self,
        ability: &TriggeredAbility,
        source: GroupId,
        pile: &Qty,
        controller: usize,
        state: &ObjectState,
        event: &GameEvent,
    ) -> Option<(TriggerContext, Qty)> {
        let matches = |from: FilterSource| {
            self.matches_event_trigger(ability, from, controller, state, event)
        };
        let for_itself = matches(FilterSource::Object(source));
        let Trigger::Event { event: pattern, .. } = &ability.trigger else {
            return None;
        };
        let always_itself = matches!(
            pattern,
            EventPattern::ClassLevelUp { .. } | EventPattern::UnlocksDoor { .. }
        );
        let (context, sources) = if always_itself || *pile <= Qty::ONE {
            (for_itself?, Qty::ONE)
        } else if mentions(pattern, &*SELF_REF) {
            let each_sees_another = is_one_or_more(ability) && event.qty > Qty::ONE;
            let others = if each_sees_another {
                pile.clone()
            } else {
                pile - &Qty::ONE
            };
            match (for_itself, matches(FilterSource::OtherOfPile(source))) {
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

    pub(crate) fn move_waiting_abilities(
        &mut self,
        from: GroupId,
        to: GroupId,
        moved: &Qty,
        before: &Qty,
    ) {
        let mut index = 0;
        while index < self.stack.len() {
            let Some(run) = self.stack.get_from_top(index) else {
                break;
            };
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
                if qty.is_positive()
                    && self.give_run_to(index, &qty, from, to) == RunHandOff::SplitOff
                {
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

    fn give_run_to(&mut self, index: usize, qty: &Qty, from: GroupId, to: GroupId) -> RunHandOff {
        let id = self.gen_group_id();
        if self.stack.split_run_at_from_top(index, qty, id, |state| {
            rename_stack_ability(state, from, to);
        }) {
            RunHandOff::SplitOff
        } else {
            RunHandOff::WholeRun
        }
    }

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

    fn makes_linked_tokens(&self, run: &Group) -> bool {
        matches!(&run.state.kind, ObjectKind::Ability(ability)
            if makes_tokens(&ability.effects)
                && (crate::granter::needs_granter(&ability.effects)
                    || self.finds_what_it_created(ability.source_group_id)))
    }

    pub(crate) fn ready_top_of_stack(&mut self) -> Option<WholePile> {
        while let Some(top) = self.stack.top().cloned() {
            let piles = self.piles_acted_on(&top);
            let Some((pile, qty)) = piles.first().cloned() else {
                break;
            };
            let spread = share(&top.qty, &qty, &qty) == top.qty;
            if piles.len() == 1
                && spread
                && !self.makes_linked_tokens(&top)
                && crate::batch::can_batch_effects(self, &top)
            {
                return Some(WholePile { group: pile, qty });
            }
            let Some(single) = self.split_and_pin_one(ZoneId::Battlefield, pile) else {
                break;
            };
            let still_means_pile = self
                .stack
                .top()
                .is_some_and(|run| self.piles_acted_on(run).iter().any(|(id, _)| *id == pile));
            if still_means_pile {
                self.give_run_to(0, &Qty::ONE, pile, single);
            }
        }
        if let Some(top) = self.stack.top().cloned()
            && top.qty > Qty::ONE
            && !crate::batch::can_batch_resolve(self, &top)
        {
            let single_id = self.gen_group_id();
            if let Some(single) = self.stack.split_off(top.id, &Qty::ONE, single_id) {
                self.stack.push_top_unmerged(single);
            }
        }
        None
    }
}

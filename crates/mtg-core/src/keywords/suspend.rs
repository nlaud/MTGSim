use super::vanishing::{loses_a_time_counter_at_upkeep, when_last_time_counter_is_removed};
use crate::continuous::{ContinuousEffectRecord, EffectFilter};
use crate::decision::{CastBlock, DecisionError, PriorityAction, SpecialActionKind};
use crate::game::{Game, LogEvent};
use crate::mana_by_hand::Payment;
use crate::object::{Group, GroupId, ObjectKind};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{CastCopyState, PendingResolutionChoice, ResolutionContext};
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::keyword::{KeywordAbility, KeywordId};
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::trigger::{TriggerZones, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) const LEAST_X: u32 = 1;

pub(crate) struct SuspendOption {
    pub cost: Vec<Cost>,
    pub count: Value,
}

pub(super) fn triggers() -> Vec<TriggeredAbility> {
    [
        loses_a_time_counter_at_upkeep(),
        when_last_time_counter_is_removed(vec![Effect::PlayExiled { suspended: true }]),
    ]
    .into_iter()
    .map(|trigger| TriggeredAbility {
        functions_in: Some(TriggerZones::Only(ZoneKind::Exile)),
        ..trigger
    })
    .collect()
}

impl Game {
    fn has_suspend_in(&self, card: &Group, zone: ZoneId) -> bool {
        self.abilities_in_zone(card, zone)
            .iter()
            .any(|ability| super::is_keyword(ability, KeywordId::Suspend))
    }

    pub fn is_suspended(&self, card: &Group) -> bool {
        !card.state.face_down
            && card
                .state
                .counters
                .get(&CounterKind::Time)
                .is_some_and(Qty::is_positive)
            && self.has_suspend_in(card, ZoneId::Exile)
    }

    pub(crate) fn suspended_cards_of(&self, owner: usize) -> Vec<GroupId> {
        self.exile
            .groups
            .iter()
            .filter(|card| card.state.owner.0 == owner && self.is_suspended(card))
            .map(|card| card.id)
            .collect()
    }

    pub(crate) fn suspend_options(&self, card: &Group, seat: usize) -> Vec<SuspendOption> {
        self.abilities_in_zone(card, ZoneId::Hand(seat))
            .iter()
            .filter_map(|ability| match ability.as_ref() {
                Ability::KeywordWith(keyword)
                    if keyword.kind == KeywordId::Suspend && !keyword.cost.is_empty() =>
                {
                    Some(SuspendOption {
                        cost: keyword.cost.clone(),
                        count: keyword.value.clone()?,
                    })
                }
                _ => None,
            })
            .collect()
    }

    pub(crate) fn suspend_actions(&self, seat: usize, card: &Group) -> Vec<PriorityAction> {
        let options = self.suspend_options(card, seat);
        if options.is_empty() || !self.could_begin_to_cast(seat, card) {
            return Vec::new();
        }
        options
            .iter()
            .enumerate()
            .filter(|(_, option)| self.can_pay_special_costs(seat, card.id, &option.cost, LEAST_X))
            .map(|(option, _)| PriorityAction::Special {
                group_id: card.id,
                action: SpecialActionKind::Suspend { option },
            })
            .collect()
    }

    fn could_begin_to_cast(&self, seat: usize, card: &Group) -> bool {
        let ObjectKind::Card(card_id) = &card.state.kind else {
            return false;
        };
        let Some(def) = self.catalog.peek(card_id) else {
            return false;
        };
        let faces: Vec<_> = if def.faces.is_empty() {
            vec![&def.face]
        } else {
            def.faces.iter().collect()
        };
        faces
            .into_iter()
            .filter(|face| !face.is_land())
            .any(|face| {
                !matches!(
                    self.spell_face_blocker(seat, card.id, card_id, face),
                    Some(
                        CastBlock::SplitSecond
                            | CastBlock::Prohibited
                            | CastBlock::WrongTiming
                            | CastBlock::NeedsLegend
                    )
                )
            })
    }

    pub(crate) fn suspend_card(
        &mut self,
        seat: usize,
        card: GroupId,
        option: usize,
    ) -> Result<Payment, DecisionError> {
        let missing = || DecisionError::ObjectNotFound(card.0);
        let held = self.players[seat].hand.find(card).ok_or_else(missing)?;
        let SuspendOption { cost, count } = self
            .suspend_options(held, seat)
            .into_iter()
            .nth(option)
            .ok_or_else(missing)?;
        let name = self.public_object_name(&held.state);
        let x = self.paid_x.take();
        let special = SpecialActionKind::Suspend { option };
        if self.pay_special_costs(seat, card, special, &cost)? == Payment::ByHand {
            return Ok(Payment::ByHand);
        }
        let count = match count {
            Value::Fixed(count) => count,
            _ => x.unwrap_or(Qty::ZERO),
        };
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: card,
            from: ZoneId::Hand(seat),
            to: ZoneId::Exile,
            qty: Qty::ONE,
        });
        if let Some((ZoneId::Exile, exiled)) = self.lki.moved_to(card) {
            self.put_counters_on_exiled(exiled, &Qty::ONE, CounterKind::Time, &count);
        }
        self.log_events.push(LogEvent::Note(format!(
            "Seat {} suspends {name} with {count} time counters",
            seat + 1
        )));
        Ok(Payment::Paid)
    }

    pub(crate) fn gain_suspend(&mut self, target: &Affected, context: &ResolutionContext) {
        for (card, qty) in self.exiled_cards(target, context) {
            let Some(group) = self.exile.find(card) else {
                continue;
            };
            if self.has_suspend_in(group, ZoneId::Exile) {
                continue;
            }
            let controller = group.state.owner.0;
            let id = self.gen_effect_id();
            let timestamp = self.gen_timestamp();
            self.continuous_effects.push(ContinuousEffectRecord {
                id,
                timestamp,
                source: context.source,
                controller,
                duration: EffectDuration::Indefinite,
                modification: ContinuousModification::AddAbility(Box::new(Ability::KeywordWith(
                    KeywordAbility::with_cost(KeywordId::Suspend, Vec::new()),
                ))),
                filter: EffectFilter::AppliedObjects,
                condition: None,
            });
            self.modify_exiled_state(card, &qty, |state| state.applied_effects.push(id));
        }
    }

    pub(crate) fn offer_exiled_cards(
        &mut self,
        suspended: bool,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let queue: Vec<GroupId> = if suspended {
            vec![context.source_permanent()]
        } else {
            self.exile_link_of(context)
                .map(|link| self.linked_exiled(link))
                .unwrap_or_default()
                .into_iter()
                .map(|(card, _, _)| card)
                .collect()
        };
        context.pending = Some(PendingResolutionChoice::CastCopy(CastCopyState {
            queue,
            free: true,
            only_playable: true,
            gives_haste: suspended,
            ..CastCopyState::default()
        }));
        self.ask_next_cast_copy(context, controller);
    }

    pub(crate) fn give_suspend_haste(&mut self, spell: GroupId, seat: usize) {
        let gives_haste = self.pending_resolution.as_ref().is_some_and(|res| {
            matches!(&res.context.pending, Some(PendingResolutionChoice::CastCopy(state))
                if state.in_progress && state.gives_haste)
        });
        let is_creature = self.stack.find(spell).is_some_and(|group| {
            self.compute_characteristics(group)
                .card_types
                .contains(&mtg_ir::card_type::CardType::Creature)
        });
        if gives_haste && is_creature {
            self.lock_in_effect(
                spell,
                spell,
                seat,
                ContinuousModification::AddKeyword(KeywordId::Haste),
                EffectDuration::UntilControlLost,
            );
        }
    }
}

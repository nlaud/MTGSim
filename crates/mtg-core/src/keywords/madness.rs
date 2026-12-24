use crate::card_abilities::KeywordCast;
use crate::events::TriggerContext;
use crate::game::{Game, PendingCast};
use crate::object::GroupId;
use crate::qty::Qty;
use crate::queued_choices::QueuedChoice;
use crate::replacement::PendingEvent;
use crate::resolution::{CastCopyState, PendingResolutionChoice, ResolutionContext};
use crate::zone::ZoneId;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::trigger::{EventPattern, PlayerFilter, Trigger, TriggerZones, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn trigger(cost: Vec<Cost>) -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Event {
            event: EventPattern::Discards {
                player: PlayerFilter::You,
                filter: Some(Filter::SelfRef),
            },
            one_or_more: false,
        },
        effects: vec![Effect::CastForMadness { cost }],
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: Some(TriggerZones::Only(ZoneKind::Exile)),
    }
}

impl Game {
    pub(crate) fn madness_of(&self, seat: usize, card: GroupId) -> Vec<KeywordCast> {
        self.players[seat]
            .hand
            .find(card)
            .map_or_else(Vec::new, |group| {
                self.keyword_casts(group, ZoneId::Hand(seat), KeywordId::Madness)
            })
    }

    pub(crate) fn trigger_madness(&mut self, seat: usize, card: GroupId, casts: Vec<KeywordCast>) {
        let Some(cast) = casts
            .into_iter()
            .min_by_key(|cast| (cast.cost.len(), cast.mana().mana_value()))
        else {
            return;
        };
        let Some(state) = self.exile.find(card).map(|group| group.state.clone()) else {
            return;
        };
        let source_card = match &state.kind {
            crate::object::ObjectKind::Card(id) => Some(id.clone()),
            _ => None,
        };
        let snapshot = crate::zone::ObjectSnapshot {
            old_group_id: card,
            state,
            zone: ZoneId::Exile,
            types: None,
        };
        self.try_add_pending_trigger(
            card,
            source_card,
            0,
            trigger(cast.cost),
            seat,
            TriggerContext {
                triggering_object: Some(Box::new(snapshot)),
                triggering_player: Some(seat),
                amount: None,
                damaged_object: None,
            },
            Qty::ONE,
            None,
            None,
        );
    }

    pub(crate) fn offer_madness_cast(
        &mut self,
        cost: &[Cost],
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let Some(card) = context
            .trigger_context
            .as_ref()
            .and_then(|trigger| trigger.triggering_object.as_ref())
            .map(|snapshot| snapshot.old_group_id)
            .filter(|card| self.exile.find(*card).is_some())
        else {
            return;
        };
        let cast = KeywordCast {
            keyword: KeywordId::Madness,
            cost: cost.to_vec(),
            sacrifice: None,
        };
        if !self.can_cast_for(controller, card, &cast) {
            self.discard_uncast(card);
            return;
        }
        context.pending = Some(PendingResolutionChoice::CastCopy(CastCopyState {
            queue: vec![card],
            keyword_cast: Some(cast),
            ..CastCopyState::default()
        }));
        context
            .queued_choices
            .insert(0, QueuedChoice::DiscardUncast { card });
        self.ask_next_cast_copy(context, controller);
    }

    pub(crate) fn can_cast_for(&mut self, seat: usize, card: GroupId, cast: &KeywordCast) -> bool {
        let form = PendingCast {
            keyword_cast: Some(cast.clone()),
            ..PendingCast::new(seat, card)
        };
        let affordable = self
            .pending_spell_cost(&form, 0)
            .is_some_and(|cost| self.can_afford_pending(&form, &cost))
            && self.can_pay_keyword_cast(seat, card, cast);
        let before = self.pending_cast.replace(form);
        let castable = affordable && self.has_legal_cast_face(seat, card);
        self.pending_cast = before;
        castable
    }

    pub(crate) fn discard_uncast(&mut self, card: GroupId) {
        let Some(owner) = self.exile.find(card).map(|group| group.state.owner.0) else {
            return;
        };
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: card,
            from: ZoneId::Exile,
            to: ZoneId::Graveyard(owner),
            qty: Qty::ONE,
        });
    }
}

use crate::card_abilities::KeywordCast;
use crate::events::TriggerContext;
use crate::game::Game;
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::resolution::{CastCopyState, PendingResolutionChoice, ResolutionContext};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::trigger::{EventPattern, PlayerFilter, Trigger, TriggerZones, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn trigger(cost: Vec<Cost>) -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Event {
            event: EventPattern::CardRevealed {
                filter: Filter::SelfRef,
                player: PlayerFilter::You,
            },
            one_or_more: false,
        },
        effects: vec![Effect::CastForMiracle { cost }],
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: Some(TriggerZones::Only(ZoneKind::Hand)),
    }
}

fn is_miracle(effects: &[Effect]) -> bool {
    matches!(effects, [Effect::CastForMiracle { .. }])
}

impl Game {
    pub(crate) fn miracle_cost(&self, seat: usize, card: GroupId) -> Vec<Cost> {
        self.players[seat]
            .hand
            .find(card)
            .map(|group| self.keyword_casts(group, ZoneId::Hand(seat), KeywordId::Miracle))
            .unwrap_or_default()
            .into_iter()
            .min_by_key(|cast| cast.mana().mana_value())
            .map(|cast| cast.cost)
            .unwrap_or_default()
    }

    pub(crate) fn trigger_miracle(&mut self, seat: usize, card: GroupId, cost: Vec<Cost>) {
        let Some(state) = self.players[seat]
            .hand
            .find(card)
            .map(|group| group.state.clone())
        else {
            return;
        };
        let source_card = match &state.kind {
            ObjectKind::Card(id) => Some(id.clone()),
            _ => None,
        };
        let snapshot = ObjectSnapshot {
            old_group_id: card,
            state,
            zone: ZoneId::Hand(seat),
            types: None,
        };
        self.try_add_pending_trigger(
            card,
            source_card,
            0,
            trigger(cost),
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

    pub(crate) fn offer_miracle_cast(
        &mut self,
        cost: &[Cost],
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let card = context.source_permanent();
        let cast = KeywordCast {
            keyword: KeywordId::Miracle,
            cost: cost.to_vec(),
            sacrifice: None,
        };
        if !self.can_cast_for(controller, card, &cast) {
            return;
        }
        context.pending = Some(PendingResolutionChoice::CastCopy(CastCopyState {
            queue: vec![card],
            keyword_cast: Some(cast),
            ..CastCopyState::default()
        }));
        self.ask_next_cast_copy(context, controller);
    }

    pub(crate) fn stays_revealed_for_miracle(&self, card: GroupId) -> bool {
        let waiting = self
            .pending_triggers
            .iter()
            .any(|trigger| trigger.source_group_id == card && is_miracle(&trigger.ability.effects));
        let on_the_stack = self.stack.iter_top_to_bottom().any(|group| {
            matches!(&group.state.kind, ObjectKind::Ability(ability)
                if ability.source_group_id == card && is_miracle(&ability.effects))
        });
        let resolving = self.pending_resolution.as_ref().is_some_and(|resolution| {
            is_miracle(&resolution.effects) && resolution.context.source_permanent() == card
        });
        waiting || on_the_stack || resolving
    }
}

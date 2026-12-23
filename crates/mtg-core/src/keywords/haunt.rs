use crate::game::Game;
use crate::object::{GroupId, ObjectKind, ObjectState};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::TriggeredAbility;

pub(super) fn trigger() -> TriggeredAbility {
    super::dies(vec![Effect::ExileHaunting {
        target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
            Filter::HasType(CardType::Creature),
        ))),
    }])
}

impl Game {
    pub(crate) fn exile_haunting(
        &mut self,
        target: &Affected,
        controller: usize,
        context: &ResolutionContext,
    ) {
        for _ in 0..context.batch_qty.to_usize().unwrap_or(1) {
            self.exile_one_haunting(target, controller, context);
        }
    }

    fn exile_one_haunting(
        &mut self,
        target: &Affected,
        controller: usize,
        context: &ResolutionContext,
    ) {
        let source = context.source_permanent();
        let card = match self.lki.moved_to(source) {
            Some((ZoneId::Graveyard(_), moved)) => moved,
            _ => source,
        };
        let Some((from @ ZoneId::Graveyard(_), state)) = self.card_to_return(card, false) else {
            return;
        };
        let Some((haunted, _, _)) = self
            .get_affected_groups(target, controller, context)
            .into_iter()
            .next()
        else {
            return;
        };
        self.lki.record(card, state, from);
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: card,
            from,
            to: ZoneId::Exile,
            qty: Qty::ONE,
        });
        let Some((ZoneId::Exile, landed)) = self.lki.moved_to(card) else {
            return;
        };
        let Some(ghost) = self.split_and_pin_one(ZoneId::Exile, landed) else {
            return;
        };
        self.modify_battlefield_state(haunted, &Qty::ONE, |state| state.haunted_by.push(ghost));
    }

    pub(crate) fn trigger_haunt_of_spell(&mut self, card: GroupId, state: &ObjectState, qty: &Qty) {
        let ObjectKind::Card(card_id) = &state.kind else {
            return;
        };
        let zone = ZoneId::Graveyard(state.owner.0);
        let group = crate::object::Group::new(card, qty.clone(), state.clone());
        let haunts = self.abilities_in_zone(&group, zone);
        for (index, ability) in haunts.iter().enumerate() {
            if matches!(ability, Ability::KeywordWith(keyword) if keyword.kind == KeywordId::Haunt)
            {
                self.try_add_pending_trigger(
                    card,
                    Some(card_id.clone()),
                    index,
                    trigger(),
                    state.owner.0,
                    crate::events::TriggerContext::default(),
                    qty.clone(),
                    None,
                    None,
                );
            }
        }
    }
}

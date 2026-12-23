use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use mtg_ir::card_type::CardType;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub(crate) fn infects_for(&self, source: GroupId) -> Option<usize> {
        self.controller_of_source_with(source, KeywordId::Infect)
    }

    pub(crate) fn withers_for(&self, source: GroupId) -> Option<usize> {
        self.controller_of_source_with(source, KeywordId::Wither)
            .or_else(|| self.infects_for(source))
    }

    pub(crate) fn wither_creature(
        &mut self,
        creature: GroupId,
        copies: &Qty,
        damage: &Qty,
        by: usize,
        deathtouch: bool,
    ) -> Option<GroupId> {
        let is_creature = self.battlefield.find(creature).is_some_and(|group| {
            self.with_characteristics(group, |c| c.card_types.contains(&CardType::Creature))
        });
        if !is_creature {
            return None;
        }
        let hurt = self.modify_battlefield_state(creature, copies, |state| {
            state.deathtouch_damage |= deathtouch;
        })?;
        self.pin_in_place(hurt);
        let holder = self
            .battlefield
            .find(hurt)
            .map_or(by, |group| self.effective_controller(group));
        self.apply_and_execute_event(PendingEvent::PutCounters {
            object: hurt,
            controller: holder,
            counter: CounterKind::M1M1,
            count: damage * &Qty::from(self.counters_put_factor(by, CounterKind::M1M1)),
            qty: copies.clone(),
        });
        Some(hurt)
    }
}

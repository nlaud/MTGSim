use crate::game::Game;
use crate::object::GroupId;
use mtg_ir::ability::StaticAbility;
use mtg_ir::card_type::CardType;
use mtg_ir::obj_ref::CounterKind;
use mtg_ir::replacement::ReplacementKind;

pub(super) fn enters_with() -> StaticAbility {
    super::as_enters(ReplacementKind::Sunburst, None)
}

impl Game {
    pub(crate) fn sunburst_counter(&self, entering: GroupId) -> CounterKind {
        let creature = self
            .copiable_values_of(entering)
            .is_some_and(|values| values.card_types.contains(&CardType::Creature));
        if creature {
            CounterKind::P1P1
        } else {
            CounterKind::Charge
        }
    }
}

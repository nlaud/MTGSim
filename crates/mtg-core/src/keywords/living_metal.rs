use mtg_ir::ability::StaticAbility;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::filter::Filter;
use mtg_ir::trigger::Condition;

pub(super) fn creature_in_your_turn() -> StaticAbility {
    StaticAbility {
        filter: Filter::SelfRef,
        modifications: vec![
            ContinuousModification::AddType(CardType::Artifact),
            ContinuousModification::AddType(CardType::Creature),
        ],
        condition: Some(Condition::YourTurn),
        replacement: None,
    }
}

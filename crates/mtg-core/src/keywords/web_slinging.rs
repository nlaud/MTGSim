use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::Value;
use mtg_ir::qty::Qty;

pub(crate) fn return_a_tapped_creature() -> Cost {
    Cost::ReturnToHand {
        filter: Filter::And(vec![Filter::Tapped, Filter::HasType(CardType::Creature)]),
        count: Value::Fixed(Qty::ONE),
    }
}

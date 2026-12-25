use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::Value;
use mtg_ir::qty::Qty;

pub(crate) fn cost(spell: &CardFace) -> Vec<Cost> {
    vec![Cost::TapUntapped {
        filter: Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::Or(spell.colors().into_iter().map(Filter::Color).collect()),
        ]),
        count: Value::Fixed(Qty::from(2)),
    }]
}

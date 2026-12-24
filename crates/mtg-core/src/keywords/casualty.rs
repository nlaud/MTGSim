use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{Cmp, ObjProperty, Value};
use mtg_ir::qty::Qty;

pub(crate) fn cost(power: Option<&Value>) -> Vec<Cost> {
    vec![Cost::Sacrifice {
        filter: Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::PropertyCompare {
                prop: ObjProperty::Power,
                cmp: Cmp::GreaterOrEqual,
                value: Box::new(power.cloned().unwrap_or(Value::Fixed(Qty::ONE))),
            },
        ]),
        count: Value::Fixed(Qty::ONE),
    }]
}

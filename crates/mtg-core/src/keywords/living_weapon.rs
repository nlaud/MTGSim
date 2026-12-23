use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::mana::Color;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn trigger() -> TriggeredAbility {
    super::event_trigger(
        EventPattern::ZoneChange {
            filter: Filter::SelfRef,
            from: None,
            to: Some(ZoneKind::Battlefield),
        },
        vec![
            Effect::CreateToken {
                count: Value::Fixed(crate::qty::Qty::ONE),
                power: 0,
                toughness: 0,
                colors: vec![Color::Black],
                subtypes: vec!["Phyrexian".to_string(), "Germ".to_string()],
                card_types: Vec::new(),
                keywords: Vec::new(),
                abilities: Vec::new(),
                player: PlayerRef::You,
                name: None,
                supertypes: Vec::new(),
            },
            Effect::AttachToCreatedToken,
        ],
    )
}

use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::Color;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::trigger::TriggeredAbility;

pub(super) fn trigger(count: Value) -> TriggeredAbility {
    super::dies(vec![Effect::CreateToken {
        count,
        power: 1,
        toughness: 1,
        colors: vec![Color::White, Color::Black],
        subtypes: vec!["Spirit".to_string()],
        card_types: Vec::new(),
        keywords: vec![KeywordId::Flying],
        abilities: Vec::new(),
        player: PlayerRef::You,
        name: None,
        supertypes: Vec::new(),
    }])
}

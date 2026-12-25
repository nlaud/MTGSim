use mtg_ir::ability::Ability;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;

pub(crate) fn add_encoding(abilities: &mut [Ability]) {
    if !abilities.contains(&Ability::Keyword(KeywordId::Cipher)) {
        return;
    }
    let last_spell = abilities
        .iter_mut()
        .rev()
        .find_map(|ability| match ability {
            Ability::Spell(effects) => Some(effects),
            _ => None,
        });
    if let Some(effects) = last_spell {
        effects.push(Effect::Encode);
    }
}

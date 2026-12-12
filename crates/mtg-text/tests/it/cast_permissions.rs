//! Parser tests for prohibitions on casting and "as though it had flash" permissions.
//! Every card here is invented, and its wording is invented too.

use mtg_ir::continuous::{CastScope, ContinuousModification};
use mtg_ir::filter::Filter;
use mtg_ir::{Ability, CardFace};
use mtg_text::ParseError;

fn parse(type_line: &str, text: &str) -> Result<CardFace, ParseError> {
    mtg_text::parse_single_face(
        "Test Card",
        Some("{1}"),
        type_line,
        Some(text),
        None,
        None,
        None,
        None,
    )
}

fn only_static(face: &CardFace) -> &mtg_ir::StaticAbility {
    match &face.abilities[0] {
        Ability::Static(s) => s,
        other => panic!("expected a static ability, got {other:?}"),
    }
}

#[test]
fn opponents_cannot_cast_instant_spells() {
    let face = parse("Enchantment", "Your opponents can't cast instant spells.").unwrap();
    let s = only_static(&face);
    assert_eq!(
        s.modifications,
        vec![ContinuousModification::CantCastSpells(CastScope::Opponents)]
    );
}

#[test]
fn players_cannot_cast_spells() {
    let face = parse("Enchantment", "Players can't cast spells.").unwrap();
    assert_eq!(
        only_static(&face).modifications,
        vec![ContinuousModification::CantCastSpells(CastScope::Players)]
    );
}

#[test]
fn a_spell_may_be_cast_as_though_it_had_flash() {
    let face = parse("Sorcery", "You may cast ~ as though it had flash.").unwrap();
    let s = only_static(&face);
    assert_eq!(s.filter, Filter::SelfRef);
    assert_eq!(
        s.modifications,
        vec![ContinuousModification::CastAsThoughFlash]
    );
}

#[test]
fn creature_spells_may_be_cast_as_though_they_had_flash_if_a_condition_holds() {
    let face = parse(
        "Creature",
        "You may cast creature spells as though they had flash if you control an artifact.",
    );
    let face = face.unwrap();
    let s = only_static(&face);
    assert!(s.condition.is_some());
    assert_eq!(
        s.modifications,
        vec![ContinuousModification::CastAsThoughFlash]
    );
}

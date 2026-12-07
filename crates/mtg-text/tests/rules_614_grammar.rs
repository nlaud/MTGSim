//! Parser tests for the replacement and prevention clauses added for rules 614 to 616.
//! Every card here is invented, and its wording is invented too.

use mtg_ir::effect::Effect;
use mtg_ir::replacement::{DamageModification, ReplacementKind};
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

fn replacement_of(face: &CardFace) -> &ReplacementKind {
    match &face.abilities[0] {
        Ability::Static(sa) => &sa.replacement.as_ref().expect("a replacement effect").kind,
        other => panic!("expected a static ability, got {other:?}"),
    }
}

#[test]
fn a_static_effect_can_prevent_part_of_the_damage_to_a_player() {
    let face = parse(
        "Artifact",
        "If a source would deal damage to you, prevent one of that damage.",
    )
    .unwrap();
    assert!(matches!(
        replacement_of(&face),
        ReplacementKind::Damage {
            modification: DamageModification::Reduce(_),
            ..
        }
    ));
}

#[test]
fn a_static_effect_can_add_to_the_damage_to_a_kind_of_permanent() {
    let face = parse(
        "Artifact",
        "If a source would deal damage to a creature you control, it deals that much damage plus 2 instead.",
    )
    .unwrap();
    assert!(matches!(
        replacement_of(&face),
        ReplacementKind::Damage {
            modification: DamageModification::Add(_),
            ..
        }
    ));
}

#[test]
fn an_effect_can_change_who_controls_a_permanent_as_it_enters() {
    let face = parse(
        "Enchantment",
        "If a creature would enter the battlefield under an opponent's control, it enters under your control instead.",
    )
    .unwrap();
    assert!(matches!(
        replacement_of(&face),
        ReplacementKind::EntersUnderControl { .. }
    ));
}

#[test]
fn a_spell_can_replace_part_of_its_own_effect() {
    let face = parse(
        "Instant",
        "~ deals 2 damage to target player. If you control a creature, ~ deals 4 damage to that player instead.",
    )
    .unwrap();
    let effects = face.spell_effects();
    println!("{effects:#?}");
    assert_eq!(effects.len(), 1);
    assert!(matches!(effects[0], Effect::IfElse { .. }));
}

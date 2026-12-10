//! Parser tests for effects that make activated abilities cost more or less to activate
//! (rules 602.1e and 602.4). Every card here is invented, and its wording is invented too.

use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::Effect;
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

#[test]
fn a_reduction_with_a_floor_of_one_mana() {
    let face = parse(
        "Artifact",
        "Activated abilities of artifacts you control cost {2} less to activate. This effect cannot reduce a cost below one mana.",
    )
    .unwrap();
    let Ability::Static(s) = &face.abilities[0] else {
        panic!("expected a static ability, got {:?}", face.abilities);
    };
    assert_eq!(
        s.modifications,
        vec![ContinuousModification::ActivationCostChange {
            generic: 2,
            increase: false,
            floor_one: true,
            except_mana: false,
        }]
    );
}

#[test]
fn an_increase_that_leaves_mana_abilities_alone() {
    let face = parse(
        "Enchantment",
        "Activated abilities of artifacts cost {2} more to activate unless they're mana abilities.",
    )
    .unwrap();
    let Ability::Static(s) = &face.abilities[0] else {
        panic!("expected a static ability, got {:?}", face.abilities);
    };
    assert_eq!(
        s.modifications,
        vec![ContinuousModification::ActivationCostChange {
            generic: 2,
            increase: true,
            floor_one: false,
            except_mana: true,
        }]
    );
}

#[test]
fn an_effect_for_the_turn() {
    let face = parse(
        "Artifact",
        "{1}: Activated abilities of artifacts you control cost {1} less to activate this turn.",
    )
    .unwrap();
    let Ability::Activated { effects, .. } = &face.abilities[0] else {
        panic!("expected an activated ability, got {:?}", face.abilities);
    };
    let Effect::Continuous { modifications, .. } = &effects[0] else {
        panic!("expected a continuous effect, got {effects:?}");
    };
    assert!(matches!(
        modifications[0],
        ContinuousModification::ActivationCostChange {
            generic: 1,
            increase: false,
            ..
        }
    ));
}

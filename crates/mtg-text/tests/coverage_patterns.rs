//! Parser tests for common Oracle patterns, one group per pattern.
//! Every card here is invented, and its wording is invented too.

use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::mana::Color;
use mtg_ir::trigger::Condition;
use mtg_ir::{Ability, CardFace};
use mtg_text::ParseError;

fn parse(
    name: &str,
    cost: Option<&str>,
    type_line: &str,
    text: &str,
    pt: Option<(&str, &str)>,
) -> Result<CardFace, ParseError> {
    mtg_text::parse_single_face(
        name,
        cost,
        type_line,
        Some(text),
        pt.map(|p| p.0),
        pt.map(|p| p.1),
        None,
        None,
    )
}

fn instant(text: &str) -> Result<CardFace, ParseError> {
    parse("Test Spell", Some("{2}{U}"), "Instant", text, None)
}

fn sorcery(text: &str) -> Result<CardFace, ParseError> {
    parse("Test Spell", Some("{2}{U}"), "Sorcery", text, None)
}

fn static_of(face: &CardFace, index: usize) -> &mtg_ir::StaticAbility {
    match &face.abilities[index] {
        Ability::Static(s) => s,
        other => panic!("expected a static ability, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------------------------
// "costs {N} less to cast if it targets ..."
// ---------------------------------------------------------------------------------------------

#[test]
fn self_cost_reduction_when_it_targets_a_green_creature() {
    let face = instant(
        "This spell costs {2} less to cast if it targets a green creature.\nDestroy target creature.",
    )
    .expect("parse");
    let s = static_of(&face, 0);
    assert_eq!(s.filter, Filter::SelfRef);
    assert!(matches!(
        s.modifications.as_slice(),
        [ContinuousModification::CostReduction(_)]
    ));
    match &s.condition {
        Some(Condition::TargetsMatch(Filter::And(parts))) => {
            assert!(parts.contains(&Filter::Color(Color::Green)));
        }
        other => panic!("{other:?}"),
    }
    assert!(
        matches!(&face.abilities[1], Ability::Spell(effs) if matches!(effs[0], Effect::Destroy { .. }))
    );
}

#[test]
fn self_cost_reduction_when_it_targets_an_attacking_creature() {
    let face = instant(
        "This spell costs {3} less to cast if it targets an attacking creature.\nDestroy target creature.",
    )
    .expect("parse");
    assert!(matches!(
        static_of(&face, 0).condition,
        Some(Condition::TargetsMatch(_))
    ));
}

// ---------------------------------------------------------------------------------------------
// Clauses joined by "and" that share a subject
// ---------------------------------------------------------------------------------------------

#[test]
fn two_verbs_share_the_subject() {
    let face = sorcery("You draw two cards and lose 3 life.").expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => {
            assert!(matches!(effs[0], Effect::Draw { .. }));
            assert!(matches!(effs[1], Effect::LoseLife { .. }));
            assert_eq!(effs.len(), 2);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_granted_trigger_may_do_two_things() {
    let face = parse(
        "Test Lash",
        Some("{2}"),
        "Artifact - Equipment",
        "Equipped creature gets +1/+0 and has \"Whenever this creature attacks alone, you draw a card and lose 1 life.\"\nEquip {1}",
        None,
    )
    .expect("parse");
    let s = static_of(&face, 0);
    match &s.modifications[1] {
        ContinuousModification::AddAbility(ab) => match ab.as_ref() {
            Ability::Triggered(t) => assert_eq!(t.effects.len(), 2),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_dangling_and_without_a_clause_is_rejected() {
    assert!(sorcery("You draw a card and banana.").is_err());
}

//! Parser tests for clauses added for the rules of chapter 6: state triggers, triggers on a
//! player losing, tapping for mana, "Cast this spell only during" and "Activate only as an
//! instant". Every card here is invented, and its wording is invented too.

use mtg_ir::ability::ActivationRestriction;
use mtg_ir::continuous::{CastTiming, ContinuousModification};
use mtg_ir::trigger::{EventPattern, Trigger};
use mtg_ir::{Ability, CardFace};
use mtg_text::ParseError;

fn parse(type_line: &str, text: &str, pt: Option<(&str, &str)>) -> Result<CardFace, ParseError> {
    mtg_text::parse_single_face(
        "Test Card",
        Some("{1}"),
        type_line,
        Some(text),
        pt.map(|p| p.0),
        pt.map(|p| p.1),
        None,
        None,
    )
}

fn trigger_of(face: &CardFace) -> &Trigger {
    match &face.abilities[0] {
        Ability::Triggered(t) => &t.trigger,
        other => panic!("expected a triggered ability, got {other:?}"),
    }
}

#[test]
fn a_state_trigger_has_a_condition_instead_of_an_event() {
    let face = parse(
        "Creature",
        "When you control no other creatures, destroy this creature.",
        Some(("1", "1")),
    )
    .unwrap();
    assert!(matches!(trigger_of(&face), Trigger::State(_)));
}

#[test]
fn a_life_total_state_trigger_parses() {
    let face = parse(
        "Enchantment",
        "Whenever you have 5 or less life, you gain 1 life.",
        None,
    )
    .unwrap();
    assert!(matches!(trigger_of(&face), Trigger::State(_)));
}

#[test]
fn a_player_losing_the_game_is_an_event() {
    let face = parse(
        "Enchantment",
        "Whenever an opponent loses the game, you gain 5 life.",
        None,
    )
    .unwrap();
    assert!(matches!(
        trigger_of(&face),
        Trigger::Event {
            event: EventPattern::LosesGame { .. },
            ..
        }
    ));
}

#[test]
fn tapping_a_land_for_mana_is_an_event() {
    let face = parse(
        "Enchantment",
        "Whenever you tap a land for mana, add {G}.",
        None,
    )
    .unwrap();
    assert!(matches!(
        trigger_of(&face),
        Trigger::Event {
            event: EventPattern::TappedForMana { .. },
            ..
        }
    ));
}

#[test]
fn a_spell_can_be_limited_to_a_time_of_the_game() {
    let face = parse(
        "Instant",
        "Cast ~ only during an opponent's turn.\n~ deals 1 damage to any target.",
        None,
    )
    .unwrap();
    match &face.abilities[0] {
        Ability::Static(s) => assert_eq!(
            s.modifications,
            vec![ContinuousModification::CastOnlyDuring(
                CastTiming::OpponentsTurn
            )]
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_ability_can_be_limited_to_instant_timing() {
    let face = parse(
        "Artifact",
        "{1}: You gain 1 life. Activate only as an instant.",
        None,
    )
    .unwrap();
    match &face.abilities[0] {
        Ability::Activated { restrictions, .. } => {
            assert_eq!(restrictions, &vec![ActivationRestriction::AsInstant])
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_ability_with_a_target_is_not_a_mana_ability() {
    let face = parse(
        "Artifact",
        "{T}: Add {C}. Target creature gets +5/+2 until end of turn.",
        None,
    )
    .unwrap();
    match &face.abilities[0] {
        Ability::Activated {
            is_mana_ability, ..
        } => assert!(!is_mana_ability),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_colon_inside_a_quoted_ability_does_not_make_the_line_an_activated_ability() {
    let face = parse(
        "Enchantment - Aura",
        "Enchant creature\nEnchanted creature has \"{1}: You gain 1 life.\"",
        None,
    )
    .unwrap();
    assert!(
        face.abilities
            .iter()
            .any(|a| matches!(a, Ability::Static(_)))
    );
}

#[test]
fn loyalty_cost_change_static_ability_parses() {
    let face = parse(
        "Artifact",
        "Loyalty abilities of planeswalkers you control cost an additional [+1] to activate.",
        None,
    )
    .unwrap();
    match &face.abilities[0] {
        Ability::Static(s) => assert_eq!(
            s.modifications,
            vec![ContinuousModification::LoyaltyCostChange { delta: 1 }]
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn section_608_clauses_parse() {
    use mtg_ir::effect::Effect;
    use mtg_ir::obj_ref::Value;
    use mtg_ir::trigger::EventPattern;

    let cant_enter = parse(
        "Enchantment",
        "Creatures can't enter the battlefield.",
        None,
    )
    .unwrap();
    assert!(matches!(
        &cant_enter.abilities[0],
        Ability::Static(s) if s.modifications == vec![ContinuousModification::CantEnterBattlefield]
    ));

    let attacked = parse(
        "Sorcery",
        "You gain 1 life for each creature you attacked with this turn.",
        None,
    )
    .unwrap();
    assert!(matches!(
        &attacked.abilities[0],
        Ability::Spell(effs) if matches!(&effs[0], Effect::GainLife { amount: Value::CreaturesAttackedThisTurn, .. })
    ));

    let exile_cast = parse(
        "Sorcery",
        "Exile the top card of your library. You may cast it for free.",
        None,
    )
    .unwrap();
    assert!(matches!(
        &exile_cast.abilities[0],
        Ability::Spell(effs) if matches!(&effs[0], Effect::ExileTopOfLibrary { .. })
            && matches!(&effs[1], Effect::MayCastResult { step: 0, without_paying: true })
    ));

    let resolved = parse(
        "Enchantment",
        "Whenever a spell resolves, you gain 1 life.",
        None,
    )
    .unwrap();
    assert!(matches!(
        trigger_of(&resolved),
        Trigger::Event {
            event: EventPattern::SpellResolved,
            ..
        }
    ));
}

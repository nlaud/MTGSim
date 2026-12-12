//! Regression tests: the parser accounts for every clause of a card, or rejects the card.
//! Every card here is invented.

use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{Cmp, CounterKind, ObjRef, Value};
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

fn creature(text: &str) -> Result<CardFace, ParseError> {
    parse(
        "Test Beast",
        Some("{2}{G}"),
        "Creature - Beast",
        text,
        Some(("3", "3")),
    )
}

fn static_of(face: &CardFace, index: usize) -> &mtg_ir::StaticAbility {
    match &face.abilities[index] {
        Ability::Static(s) => s,
        other => panic!("expected a static ability, got {other:?}"),
    }
}

#[test]
fn leftover_words_make_the_card_unsupported() {
    let err = parse(
        "Test Bolt",
        Some("{R}"),
        "Instant",
        "~ deals 2 damage to any target unless that player discards a card.",
        None,
    )
    .expect_err("a dropped condition");
    assert!(err.to_string().contains("unless"), "{err}");
}

#[test]
fn a_keyword_line_with_other_words_is_not_a_keyword_line() {
    assert!(creature("Flying, banana").is_err());
    assert!(creature("Flying\n\"Quoted\"").is_err());
}

#[test]
fn life_total_condition_on_a_static_pump() {
    let face =
        creature("This creature gets +3/+2 as long as you have 30 or more life.").expect("parse");
    let s = static_of(&face, 0);
    assert_eq!(
        s.modifications,
        vec![ContinuousModification::ModifyPt {
            power: 3,
            toughness: 2
        }]
    );
    assert!(matches!(
        &s.condition,
        Some(Condition::LifeTotal {
            cmp: Cmp::GreaterOrEqual,
            ..
        })
    ));
}

#[test]
fn shield_counter_and_conditional_trample() {
    let face = creature(
        "This creature enters with three shield counters on it.\nThis creature has flying as long as it has a shield counter on it.",
    )
    .expect("parse");
    match &static_of(&face, 0)
        .replacement
        .as_ref()
        .expect("replacement")
        .kind
    {
        mtg_ir::ReplacementKind::EntersWithCounters { counter, .. } => {
            assert_eq!(*counter, CounterKind::Shield)
        }
        other => panic!("{other:?}"),
    }
    let trample = static_of(&face, 1);
    assert_eq!(
        trample.modifications,
        vec![ContinuousModification::AddKeyword(KeywordId::Flying)]
    );
    assert_eq!(
        trample.condition,
        Some(Condition::HasCounter {
            target: ObjRef::Source,
            counter: CounterKind::Shield
        })
    );
}

#[test]
fn cant_attack_unless_condition() {
    let face =
        creature("This creature can't attack unless you control a 2/2 creature.").expect("parse");
    let s = static_of(&face, 0);
    assert_eq!(s.modifications, vec![ContinuousModification::CantAttack]);
    assert!(
        matches!(&s.condition, Some(Condition::Not(inner)) if matches!(**inner, Condition::YouControl(_)))
    );
}

#[test]
fn cant_be_blocked_by_more_than_one_creature_is_not_unblockable() {
    let face = creature("Test Beast can't be blocked by more than one creature.").expect("parse");
    assert_eq!(
        static_of(&face, 0).modifications,
        vec![ContinuousModification::CantBeBlockedByMoreThanOne]
    );
    assert!(creature("Test Beast can't be blocked by creatures with flying.").is_err());
}

#[test]
fn aura_grants_every_part_of_its_text() {
    let face = parse(
        "Test Webbing",
        Some("{1}{G}"),
        "Enchantment - Aura",
        "Enchant creature\nEnchanted creature gets +1/+4, has reach, and is every creature type.",
        None,
    )
    .expect("parse");
    let s = static_of(&face, 0);
    assert_eq!(
        s.modifications,
        vec![
            ContinuousModification::ModifyPt {
                power: 1,
                toughness: 4
            },
            ContinuousModification::AddKeyword(KeywordId::Reach),
            ContinuousModification::AddAllCreatureTypes,
        ]
    );
}

#[test]
fn equipment_grants_a_quoted_ability() {
    let face = parse(
        "Test Pick",
        Some("{2}"),
        "Artifact - Equipment",
        "Equipped creature gets +2/+1 and has \"Whenever this creature becomes tapped, create a Treasure token.\"\nEquip {2}",
        None,
    )
    .expect("parse");
    let s = static_of(&face, 0);
    assert_eq!(s.modifications.len(), 2);
    match &s.modifications[1] {
        ContinuousModification::AddAbility(ab) => match ab.as_ref() {
            Ability::Triggered(t) => match &t.effects[0] {
                Effect::CreateToken {
                    subtypes,
                    abilities,
                    ..
                } => {
                    assert_eq!(subtypes, &vec!["Treasure".to_string()]);
                    assert_eq!(abilities.len(), 1);
                }
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn token_with_quoted_ability_and_crew() {
    let face = parse(
        "Test Pilot",
        Some("{3}{G}"),
        "Creature - Bear",
        "When this creature enters, create a 0/0 colorless Vehicle artifact token with flying, \"This creature gets +1/+1 for each Bear you control,\" and crew 2.",
        Some(("2", "2")),
    );
    // The Vehicle subtype is only known once a card has it, so register it first.
    mtg_text::registry::register_subtype("Vehicle");
    mtg_text::registry::register_subtype("Bear");
    let face = face.or_else(|_| {
        parse(
            "Test Pilot",
            Some("{3}{G}"),
            "Creature - Bear",
            "When this creature enters, create a 0/0 colorless Vehicle artifact token with flying, \"This creature gets +1/+1 for each Bear you control,\" and crew 2.",
            Some(("2", "2")),
        )
    });
    let face = face.expect("parse");
    match &face.abilities[0] {
        Ability::Triggered(t) => match &t.effects[0] {
            Effect::CreateToken {
                keywords,
                abilities,
                ..
            } => {
                assert_eq!(keywords, &vec![KeywordId::Flying]);
                assert_eq!(abilities.len(), 2);
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn predefined_token_is_not_a_zero_zero_creature() {
    let face = parse(
        "Test Gold",
        Some("{R}"),
        "Sorcery",
        "Create a Treasure token.",
        None,
    )
    .expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effects) => match &effects[0] {
            Effect::CreateToken {
                card_types,
                subtypes,
                abilities,
                ..
            } => {
                assert_eq!(card_types, &vec![mtg_ir::CardType::Artifact]);
                assert_eq!(subtypes, &vec!["Treasure".to_string()]);
                assert!(matches!(
                    &abilities[0],
                    Ability::Activated {
                        is_mana_ability: true,
                        ..
                    }
                ));
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
    assert!(
        parse(
            "Test Gold",
            Some("{R}"),
            "Sorcery",
            "Create a Mystery token.",
            None
        )
        .is_err()
    );
}

#[test]
fn it_refers_to_the_target_not_every_permanent() {
    let face = parse(
        "Test Threaten",
        Some("{2}{R}"),
        "Sorcery",
        "Tap target creature. Untap that creature. It gains haste until end of turn.",
        None,
    )
    .expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effects) => {
            assert!(matches!(
                &effects[1],
                Effect::Untap {
                    target: Affected::Ref(ObjRef::Target(0))
                }
            ));
            assert!(matches!(
                &effects[2],
                Effect::ContinuousMod {
                    affected: Affected::Ref(ObjRef::Target(0)),
                    ..
                }
            ));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn that_creature_in_a_trigger_is_the_triggering_creature() {
    let face = creature(
        "Whenever another creature you control enters, that creature gets +2/+5 until end of turn.",
    )
    .expect("parse");
    match &face.abilities[0] {
        Ability::Triggered(t) => assert!(matches!(
            &t.effects[0],
            Effect::ContinuousMod {
                affected: Affected::Ref(ObjRef::Triggering),
                ..
            }
        )),
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_mode_of_a_modal_spell_is_kept_or_the_card_is_rejected() {
    let face = parse(
        "Test Charm",
        Some("{1}{G}"),
        "Instant",
        "Choose one -\n• Creatures you control get +2/+5 until end of turn.\n• Draw a card.",
        None,
    )
    .expect("parse");
    let modes = face.modal_modes().expect("modes");
    assert_eq!(modes.modes.len(), 2);
    assert!(modes.modes.iter().all(|m| !m.effects.is_empty()));
    assert!(
        parse(
            "Test Charm",
            Some("{1}{G}"),
            "Instant",
            "Choose one -\n• Draw a card.\n• Fling a banana at the moon.",
            None,
        )
        .is_err()
    );
}

#[test]
fn kicked_modal_spell_chooses_one_or_both() {
    let face = parse(
        "Test Inscription",
        Some("{1}{G}"),
        "Instant",
        "Kicker {2}{G}\nChoose one. If this spell was kicked, choose one or both instead.\n• Draw a card.\n• You gain 3 life.",
        None,
    )
    .expect("parse");
    let modes = face.modal_modes().expect("modes");
    assert_eq!(
        modes.kicked_selection,
        Some(mtg_ir::ModeSelection::OneOrBoth)
    );
    assert_eq!(modes.modes.len(), 2);
}

#[test]
fn may_outside_a_trigger_is_not_dropped() {
    assert!(
        parse(
            "Test Study",
            Some("{U}"),
            "Sorcery",
            "You may draw a card.",
            None
        )
        .is_err()
    );
    let face = creature("When this creature enters, you may gain 2 life.").expect("parse");
    match &face.abilities[0] {
        Ability::Triggered(t) => assert!(t.optional),
        other => panic!("{other:?}"),
    }
}

#[test]
fn x_counters_and_conditional_tapped() {
    let face = parse(
        "Test Trudge",
        Some("{X}{G}"),
        "Creature - Plant",
        "This creature enters with a number of stun counters on it equal to five minus X.\nIf X is 3 or less, it enters tapped.",
        Some(("7", "7")),
    )
    .expect("parse");
    match &static_of(&face, 0)
        .replacement
        .as_ref()
        .expect("replacement")
        .kind
    {
        mtg_ir::ReplacementKind::EntersWithCounters { counter, count, .. } => {
            assert_eq!(*counter, CounterKind::Stun);
            assert!(matches!(count, Value::Difference(..)));
        }
        other => panic!("{other:?}"),
    }
    let tapped = static_of(&face, 1)
        .replacement
        .as_ref()
        .expect("replacement");
    assert!(matches!(
        tapped.condition,
        Some(Condition::Compare {
            cmp: Cmp::LessOrEqual,
            ..
        })
    ));
}

#[test]
fn counter_count_follows_spells_cast() {
    let face = creature(
        "This creature enters with a stun counter on it for each other spell cast this turn.",
    )
    .expect("parse");
    match &static_of(&face, 0)
        .replacement
        .as_ref()
        .expect("replacement")
        .kind
    {
        mtg_ir::ReplacementKind::EntersWithCounters { count, .. } => {
            assert_eq!(*count, Value::OtherSpellsCastThisTurn)
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn cost_reduction_keeps_its_condition() {
    let face = parse(
        "Test Toss",
        Some("{2}{R}{R}"),
        "Instant",
        "This spell costs {3} less to cast if you control a Vehicle.\n~ deals 4 damage to any target.",
        None,
    );
    mtg_text::registry::register_subtype("Vehicle");
    let face = face
        .or_else(|_| {
            parse(
                "Test Toss",
                Some("{2}{R}{R}"),
                "Instant",
                "This spell costs {3} less to cast if you control a Vehicle.\n~ deals 4 damage to any target.",
                None,
            )
        })
        .expect("parse");
    assert!(static_of(&face, 0).condition.is_some());
}

#[test]
fn prototype_line_with_reminder_text() {
    let faces = mtg_text::parse_card_faces(
        "Test Automaton",
        Some("{7}"),
        "Artifact Creature - Construct",
        Some("Prototype {2}{R} \u{2014} 3/2 (You may cast this spell with different mana cost, color, and size.)\nHaste"),
        Some("6"),
        Some("4"),
        None,
        None,
    )
    .expect("parse");
    assert_eq!(faces.len(), 2);
    assert_eq!(faces[1].power, Some(3));
}

#[test]
fn someone_else_gaining_control_is_rejected() {
    assert!(
        parse(
            "Test Donate",
            Some("{2}{U}"),
            "Sorcery",
            "Target player gains control of target creature you control.",
            None
        )
        .is_err()
    );
}

#[test]
fn up_to_is_rejected_not_dropped() {
    assert!(
        parse(
            "Test Rewind",
            Some("{2}{U}"),
            "Instant",
            "Untap up to four lands.",
            None
        )
        .is_err()
    );
}

#[test]
fn deckbuilding_abilities_parsed_and_audited_without_error() {
    let abilities = [
        "Partner",
        "Partner (You can have two commanders if both have partner.)",
        "Partner with Synthetic Ally",
        "Partner with Synthetic Ally (When this creature enters, target player may search.)",
        "Partner - Friends forever",
        "Partner - Character select",
        "Choose a Background",
        "Doctor's companion",
        "~ can be your commander.",
        "A deck can have any number of cards named ~.",
        "Companion - Each permanent card in your starting deck has mana value 2 or less.",
    ];

    for text in abilities {
        let f = parse(
            "Invented Legend",
            Some("{2}{W}"),
            "Legendary Creature - Human",
            text,
            Some(("2", "2")),
        )
        .expect("should parse deckbuilding ability without error");
        let mismatches = mtg_text::audit::audit_face("Invented Legend", Some(text), &f);
        assert!(
            mismatches.is_empty(),
            "mismatches for text '{text}': {mismatches:?}"
        );
    }
}

#[test]
fn defending_player_and_attack_restrictions_parse_and_audit() {
    let lines = [
        (
            "Whenever this creature attacks, defending player loses 3 life.",
            "Creature - Gremlin",
        ),
        ("Creatures can't attack you.", "Enchantment"),
        ("This creature can't attack alone.", "Creature - Soldier"),
    ];
    for (text, ty) in lines {
        let f = parse("Test Card", Some("{2}{W}"), ty, text, Some(("2", "2")))
            .expect("should parse 802 clause");
        let mismatches = mtg_text::audit::audit_face("Test Card", Some(text), &f);
        assert!(
            mismatches.is_empty(),
            "mismatches for text '{text}': {mismatches:?}"
        );
    }
}

#[test]
fn a_line_with_a_wide_character_where_a_prefix_would_end_is_rejected_not_a_crash() {
    // The prefixes of the Case lines are 9 and 11 bytes long. Each line has a two-byte
    // character across one of those offsets.
    for text in ["~ deals π damage to each creature.", "~ gains ππ life."] {
        let result = parse("Test Spark", Some("{R}"), "Instant", text, None);
        assert!(result.is_err(), "{text}: {result:?}");
    }
}

#[test]
fn a_chosen_mode_that_names_the_choosing_player_is_rejected() {
    // "That player" is the opponent who chose the mode. Nothing can name that player yet, so
    // reading it as any opponent would be wrong with more than two players.
    let text = "An opponent chooses one -\n• You gain 3 life.\n• Each creature that player controls gets -1/-1 until end of turn.";
    let result = parse("Test Gamble", Some("{B}"), "Sorcery", text, None);
    assert!(result.is_err(), "{result:?}");
}

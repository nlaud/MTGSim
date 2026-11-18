use mtg_ir::Ability;
use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::{Filter, SubtypeBatchKind, TargetController};
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::{Color, ManaColor, ManaCost};
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::{Cmp, CounterKind, ObjProperty, ObjRef, PlayerRef, Value};
use mtg_ir::qty::Qty;
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_text::{ParseError, parse_card};

#[test]
fn test_invented_creature_with_keywords() {
    let face = parse_card(
        "Test Griffin",
        Some("{2}{W}"),
        "Creature - Griffin",
        Some("Flying, vigilance"),
        Some("2"),
        Some("2"),
    )
    .expect("parse creature");

    assert_eq!(face.name, "Test Griffin");
    assert_eq!(
        face.mana_cost,
        Some(ManaCost {
            generic: 2,
            white: 1,
            ..Default::default()
        })
    );
    assert_eq!(face.card_types, vec![CardType::Creature]);
    assert_eq!(face.subtypes, vec!["Griffin"]);
    assert_eq!(face.power, Some(2));
    assert_eq!(face.toughness, Some(2));
    assert_eq!(face.keywords, vec![KeywordId::Flying, KeywordId::Vigilance]);
}

#[test]
fn test_invented_damage_spell() {
    let face = parse_card(
        "Test Zap",
        Some("{R}"),
        "Instant",
        Some("~ deals 2 damage to any target."),
        None,
        None,
    )
    .expect("parse zap");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![Effect::DealDamage {
            target: TargetSpec::single(TargetFilter::AnyTarget),
            amount: Value::Fixed(Qty::from(2)),
        }])]
    );
}

#[test]
fn test_invented_pump_and_keyword_grant() {
    let face = parse_card(
        "Test Strike",
        Some("{1}{R}"),
        "Instant",
        Some("Target creature gets +3/+0 and gains first strike until end of turn."),
        None,
        None,
    )
    .expect("parse strike");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![Effect::ContinuousMod {
            affected: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                Filter::HasType(CardType::Creature,)
            ))),
            power_mod: 3,
            toughness_mod: 0,
            keywords: vec![KeywordId::FirstStrike],
        }])]
    );
}

#[test]
fn test_invented_mass_pump_and_trample() {
    let face = parse_card(
        "Test Charge",
        Some("{2}{G}{G}"),
        "Sorcery",
        Some("Creatures you control get +3/+3 and gain trample until end of turn."),
        None,
        None,
    )
    .expect("parse charge");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![Effect::ContinuousMod {
            affected: Affected::Filtered(Filter::And(vec![
                Filter::HasType(CardType::Creature),
                Filter::Controller(TargetController::You),
            ])),
            power_mod: 3,
            toughness_mod: 3,
            keywords: vec![KeywordId::Trample],
        }])]
    );
}

#[test]
fn test_invented_destroy_non_outlaw() {
    let face = parse_card(
        "Test Banish Evil",
        Some("{1}{B}"),
        "Instant",
        Some("Destroy target non-outlaw creature."),
        None,
        None,
    )
    .expect("parse banish");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![Effect::Destroy {
            target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(Filter::And(
                vec![
                    Filter::HasType(CardType::Creature),
                    Filter::Not(Box::new(Filter::SubtypeBatch(SubtypeBatchKind::Outlaw))),
                ]
            )))),
        }])]
    );
}

#[test]
fn test_invented_exile_with_lki_power_life() {
    // Swords to Plowshares shape
    let face = parse_card(
        "Test Peaceful Banish",
        Some("{W}"),
        "Instant",
        Some("Exile target creature. Its controller gains life equal to its power."),
        None,
        None,
    )
    .expect("parse peaceful banish");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![
            Effect::Exile {
                target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                    Filter::HasType(CardType::Creature),
                ))),
            },
            Effect::GainLife {
                amount: Value::Property {
                    of: ObjRef::Target(0),
                    prop: ObjProperty::Power,
                },
                player: PlayerRef::Controller(ObjRef::Target(0)),
            },
        ])]
    );
}

#[test]
fn test_invented_destroy_with_replacement_token() {
    // Beast Within shape
    let face = parse_card(
        "Test Beast Replacement",
        Some("{2}{G}"),
        "Instant",
        Some("Destroy target permanent. Its controller creates a 3/3 green Beast creature token."),
        None,
        None,
    )
    .expect("parse beast replacement");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![
            Effect::Destroy {
                target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(Filter::And(
                    vec![],
                )))),
            },
            Effect::CreateToken {
                count: Value::Fixed(Qty::ONE),
                power: 3,
                toughness: 3,
                colors: vec![Color::Green],
                subtypes: vec!["Beast".to_string()],
                player: PlayerRef::Controller(ObjRef::Target(0)),
            },
        ])]
    );
}

#[test]
fn test_invented_bane_of_progress_shape() {
    // Bane of Progress shape on sorcery
    let face = parse_card(
        "Test Purge Artifacts",
        Some("{4}{G}{G}"),
        "Sorcery",
        Some("Destroy all artifacts and enchantments. Put a +1/+1 counter on this creature for each permanent destroyed this way."),
        None,
        None,
    )
    .expect("parse purge");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![
            Effect::Destroy {
                target: Affected::Filtered(Filter::Or(vec![
                    Filter::HasType(CardType::Artifact),
                    Filter::HasType(CardType::Enchantment),
                ])),
            },
            Effect::PutCounters {
                target: TargetSpec::single(TargetFilter::Permanent(Filter::HasType(
                    CardType::Creature
                ))),
                counter: CounterKind::P1P1,
                count: Value::Count(ObjRef::Result(0)),
            },
        ])]
    );
}

#[test]
fn test_invented_culling_ritual_shape() {
    // Culling Ritual shape
    let face = parse_card(
        "Test Culling Wave",
        Some("{2}{B}{G}"),
        "Sorcery",
        Some("Destroy each nonland permanent with mana value 2 or less. Add {B} or {G} for each permanent destroyed this way."),
        None,
        None,
    )
    .expect("parse culling wave");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![
            Effect::Destroy {
                target: Affected::Filtered(Filter::And(vec![
                    Filter::Not(Box::new(Filter::HasType(CardType::Land))),
                    Filter::PropertyCompare {
                        prop: ObjProperty::ManaValue,
                        cmp: Cmp::LessOrEqual,
                        value: Box::new(Value::Fixed(Qty::from(2))),
                    },
                ])),
            },
            Effect::AddMana {
                player: PlayerRef::You,
                mana: ManaProduction::Choice {
                    options: vec![ManaColor::Black, ManaColor::Green],
                    amount: Value::Count(ObjRef::Result(0)),
                },
            },
        ])]
    );
}

#[test]
fn test_invented_dark_ritual_shape() {
    // Dark ritual shape
    let face = parse_card(
        "Test Dark Surge",
        Some("{B}"),
        "Instant",
        Some("Add {B}{B}{B}."),
        None,
        None,
    )
    .expect("parse dark surge");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![Effect::AddMana {
            player: PlayerRef::You,
            mana: ManaProduction::Fixed(ManaCost {
                black: 3,
                ..Default::default()
            }),
        }])]
    );
}

#[test]
fn test_invented_additional_cost_ritual_shape() {
    // Culling the Weak shape
    let face = parse_card(
        "Test Blood Harvest",
        Some("{B}"),
        "Instant",
        Some("As an additional cost to cast this spell, sacrifice a creature.\nAdd {B}{B}{B}{B}."),
        None,
        None,
    )
    .expect("parse blood harvest");

    assert_eq!(
        face.additional_costs,
        vec![Cost::Sacrifice {
            filter: Filter::HasType(CardType::Creature),
            count: Value::Fixed(Qty::ONE),
        }]
    );
    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![Effect::AddMana {
            player: PlayerRef::You,
            mana: ManaProduction::Fixed(ManaCost {
                black: 4,
                ..Default::default()
            }),
        }])]
    );
}

#[test]
fn test_invented_lotus_petal_shape() {
    // Lotus Petal shape
    let face = parse_card(
        "Test Mana Gem",
        Some("{0}"),
        "Artifact",
        Some("{T}, Sacrifice this artifact: Add one mana of any color."),
        None,
        None,
    )
    .expect("parse mana gem");

    assert_eq!(
        face.abilities,
        vec![Ability::Activated {
            costs: vec![Cost::Tap, Cost::SacrificeSelf],
            effects: vec![Effect::AddMana {
                player: PlayerRef::You,
                mana: ManaProduction::AnyColor {
                    amount: Value::Fixed(Qty::ONE),
                },
            }],
            is_mana_ability: true,
        }]
    );
}

#[test]
fn test_invented_non_power_property() {
    let face = parse_card(
        "Test Knowledge",
        Some("{1}{U}"),
        "Instant",
        Some("Draw cards equal to its mana value."),
        None,
        None,
    )
    .expect("parse knowledge");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![Effect::Draw {
            count: Value::Property {
                of: ObjRef::Result(0),
                prop: ObjProperty::ManaValue,
            },
            player: PlayerRef::You,
        }])]
    );
}

#[test]
fn test_invented_basic_land_intrinsic_mana() {
    let face = parse_card(
        "Test Mountain",
        None,
        "Basic Land - Mountain",
        None,
        None,
        None,
    )
    .expect("parse mountain");

    assert_eq!(face.supertypes, vec![SuperType::Basic]);
    assert_eq!(face.card_types, vec![CardType::Land]);
    assert_eq!(face.subtypes, vec!["Mountain"]);
    assert_eq!(
        face.abilities,
        vec![Ability::Activated {
            costs: vec![Cost::Tap],
            effects: vec![Effect::AddMana {
                player: PlayerRef::You,
                mana: ManaProduction::Fixed(ManaCost {
                    red: 1,
                    ..Default::default()
                }),
            }],
            is_mana_ability: true,
        }]
    );
}

#[test]
fn test_unparsed_phrase_returns_error() {
    let err = parse_card(
        "Test Weird Card",
        Some("{1}"),
        "Artifact",
        Some("Whenever a player breathes, sing a song."),
        None,
        None,
    )
    .unwrap_err();

    match err {
        ParseError::Unparsed(phrase) => {
            assert!(phrase.contains("breathes") || phrase.contains("Whenever"));
        }
        other => panic!("Expected ParseError::Unparsed, got: {other:?}"),
    }
}

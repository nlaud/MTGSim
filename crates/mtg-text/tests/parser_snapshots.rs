use mtg_ir::Ability;
use mtg_ir::CardFace;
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
use mtg_text::ParseError;

fn parse_card(
    name: &str,
    mana_cost: Option<&str>,
    type_line: &str,
    oracle_text: Option<&str>,
    power: Option<&str>,
    toughness: Option<&str>,
) -> Result<CardFace, ParseError> {
    mtg_text::parse_card(
        name,
        mana_cost,
        type_line,
        oracle_text,
        power,
        toughness,
        None,
        None,
    )
}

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
            target: mtg_ir::effect::Affected::Target(TargetSpec::single(TargetFilter::AnyTarget)),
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
        Some("Target creature gets +4/+0 and gains first strike until end of turn."),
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
            power_mod: 4,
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
        Some("Creatures you control get +3/+2 and gain trample until end of turn."),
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
            toughness_mod: 2,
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
    let face = parse_card(
        "Test Peaceful Banish",
        Some("{W}"),
        "Instant",
        Some("Exile target creature. Its controller gains life equal to that creature's power."),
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
                until: None,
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
    mtg_text::registry::register_subtype("Beast");
    let face = parse_card(
        "Test Beast Replacement",
        Some("{2}{G}"),
        "Instant",
        Some("Destroy target permanent. Its controller creates a 4/4 green Beast creature token."),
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
                power: 4,
                toughness: 4,
                colors: vec![Color::Green],
                subtypes: vec!["Beast".to_string()],
                card_types: vec![CardType::Creature],
                keywords: vec![],
                abilities: vec![],
                player: PlayerRef::Controller(ObjRef::Target(0)),
                name: None,
                supertypes: Vec::new()
            },
        ])]
    );
}

#[test]
fn test_invented_bane_of_progress_shape() {
    let face = parse_card(
        "Test Purge Artifacts",
        Some("{4}{G}{G}"),
        "Sorcery",
        Some("Destroy all artifacts and enchantments. Put a +1/+1 counter on target creature for each permanent destroyed this way."),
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
                target: mtg_ir::effect::Affected::Target(TargetSpec::single(
                    TargetFilter::Permanent(Filter::HasType(CardType::Creature))
                )),
                counter: CounterKind::P1P1,
                count: Value::Count(ObjRef::Result(0)),
            },
        ])]
    );
}

#[test]
fn test_invented_culling_ritual_shape() {
    let face = parse_card(
        "Test Culling Wave",
        Some("{2}{B}{G}"),
        "Sorcery",
        Some("Destroy each nonland permanent with mana value 3 or less. Add {G} or {B} for each permanent destroyed this way."),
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
                        value: Box::new(Value::Fixed(Qty::from(3))),
                    },
                ])),
            },
            Effect::AddMana {
                player: PlayerRef::You,
                mana: ManaProduction::any_combination(
                    Value::Count(ObjRef::Result(0)),
                    vec![ManaColor::Black, ManaColor::Green]
                ),
            },
        ])]
    );
}

#[test]
fn test_invented_dark_ritual_shape() {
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
    let face = parse_card(
        "Test Blood Harvest",
        Some("{B}"),
        "Instant",
        Some("As an additional cost to cast this spell, sacrifice a creature you control.\nAdd {B}{B}{B}{B}."),
        None,
        None,
    )
    .expect("parse blood harvest");

    assert_eq!(
        face.additional_costs,
        vec![Cost::Sacrifice {
            filter: Filter::And(vec![
                Filter::HasType(CardType::Creature),
                Filter::Controller(TargetController::You),
            ]),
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
    let face = parse_card(
        "Test Mana Gem",
        Some("{0}"),
        "Artifact",
        Some("{T}, Sacrifice Test Mana Gem: Add one mana of any color."),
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
                mana: ManaProduction::any_combination(
                    Value::Fixed(Qty::ONE),
                    ManaColor::FIVE.to_vec()
                ),
            }],
            is_mana_ability: true,
            restrictions: Vec::new(),
        }]
    );
}

#[test]
fn test_invented_non_power_property() {
    let face = parse_card(
        "Test Knowledge",
        Some("{1}{U}"),
        "Instant",
        Some("Exile target artifact. Draw cards equal to its mana value."),
        None,
        None,
    )
    .expect("parse knowledge");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![
            Effect::Exile {
                target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                    Filter::HasType(CardType::Artifact)
                ))),
                until: None,
            },
            Effect::Draw {
                count: Value::Property {
                    of: ObjRef::Target(0),
                    prop: ObjProperty::ManaValue,
                },
                player: PlayerRef::You,
            },
        ])]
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
            restrictions: Vec::new(),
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

#[test]
fn test_invented_manamorphose_shape() {
    let face = parse_card(
        "Test Mana Shift",
        Some("{1}{R/G}"),
        "Instant",
        Some("Add two mana in any combination of colors.\nDraw a card."),
        None,
        None,
    )
    .expect("parse mana shift");

    assert_eq!(
        face.abilities,
        vec![
            Ability::Spell(vec![Effect::AddMana {
                player: PlayerRef::You,
                mana: ManaProduction::any_combination(
                    Value::Fixed(Qty::from(2)),
                    ManaColor::FIVE.to_vec()
                ),
            },]),
            Ability::Spell(vec![Effect::Draw {
                player: PlayerRef::You,
                count: Value::Fixed(Qty::ONE),
            },]),
        ]
    );
}

#[test]
fn test_invented_negate_shape() {
    let face = parse_card(
        "Test Denial",
        Some("{1}{U}"),
        "Instant",
        Some("Counter target noncreature spell."),
        None,
        None,
    )
    .expect("parse denial");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![Effect::CounterSpell {
            target: TargetSpec::single(TargetFilter::Spell(Filter::Not(Box::new(
                Filter::HasType(CardType::Creature)
            )))),
        }])]
    );
}

#[test]
fn test_invented_essence_scatter_shape() {
    let face = parse_card(
        "Test Intercept",
        Some("{1}{U}"),
        "Instant",
        Some("Counter target creature spell."),
        None,
        None,
    )
    .expect("parse intercept");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![Effect::CounterSpell {
            target: TargetSpec::single(TargetFilter::Spell(Filter::HasType(CardType::Creature))),
        }])]
    );
}

#[test]
fn test_invented_counter_spell_mv_shape() {
    let face = parse_card(
        "Test Quench Small",
        Some("{U}{U}"),
        "Instant",
        Some("Counter target spell with mana value 5 or less."),
        None,
        None,
    )
    .expect("parse quench small");

    assert_eq!(
        face.abilities,
        vec![Ability::Spell(vec![Effect::CounterSpell {
            target: TargetSpec::single(TargetFilter::Spell(Filter::PropertyCompare {
                prop: ObjProperty::ManaValue,
                cmp: Cmp::LessOrEqual,
                value: Box::new(Value::Fixed(Qty::from(5))),
            })),
        }])]
    );
}

#[test]
fn test_invented_multi_keyword_line() {
    let face = parse_card(
        "Test Angelic Sentinel",
        Some("{3}{W}{W}"),
        "Creature - Angel",
        Some("Flying, first strike, vigilance"),
        Some("4"),
        Some("4"),
    )
    .expect("parse angelic sentinel");

    assert_eq!(
        face.keywords,
        vec![
            KeywordId::Flying,
            KeywordId::FirstStrike,
            KeywordId::Vigilance
        ]
    );
    assert_eq!(
        face.abilities,
        vec![
            Ability::Keyword(KeywordId::Flying),
            Ability::Keyword(KeywordId::FirstStrike),
            Ability::Keyword(KeywordId::Vigilance),
        ]
    );
}

#[test]
fn test_invented_activated_ability_names_self() {
    let face = parse_card(
        "Synthetic Petal",
        Some("{0}"),
        "Artifact",
        Some("{T}, Sacrifice Synthetic Petal: Add one mana of any color."),
        None,
        None,
    )
    .expect("parse synthetic petal");

    assert_eq!(
        face.abilities,
        vec![Ability::Activated {
            costs: vec![Cost::Tap, Cost::SacrificeSelf],
            effects: vec![Effect::AddMana {
                player: PlayerRef::You,
                mana: ManaProduction::any_combination(
                    Value::Fixed(Qty::ONE),
                    ManaColor::FIVE.to_vec()
                ),
            }],
            is_mana_ability: true,
            restrictions: Vec::new(),
        }]
    );
}

fn first_spell(text: &str, type_line: &str) -> Result<Vec<Effect>, ParseError> {
    let face = parse_card("Test Card", Some("{1}"), type_line, Some(text), None, None)?;
    match face.abilities.into_iter().next() {
        Some(Ability::Spell(effects)) => Ok(effects),
        other => panic!("expected a spell ability, got {other:?}"),
    }
}

#[test]
fn test_invented_mana_shapes() {
    use mtg_ir::mana::ManaColor::{Green, Red};

    let mana = |text: &str| match first_spell(text, "Instant").expect("parse mana").remove(0) {
        Effect::AddMana { mana, .. } => mana,
        other => panic!("expected mana, got {other:?}"),
    };

    assert_eq!(
        mana("Add {R} or {G}."),
        ManaProduction::any_combination(Value::Fixed(Qty::ONE), vec![Red, Green])
    );
    assert_eq!(
        mana("Add three mana of any one color."),
        ManaProduction::same_color(Value::Fixed(Qty::from(3)), ManaColor::FIVE.to_vec())
    );
    assert_eq!(
        mana("Add two mana in any combination of {R} and/or {G}."),
        ManaProduction::any_combination(Value::Fixed(Qty::from(2)), vec![Red, Green])
    );
}

#[test]
fn test_invented_filters_on_every_target() {
    let counter = |text: &str| match first_spell(text, "Instant").expect("parse").remove(0) {
        Effect::CounterSpell { target } => target,
        other => panic!("expected counter, got {other:?}"),
    };
    assert_eq!(
        counter("Counter target noncreature spell.").filter,
        TargetFilter::Spell(Filter::Not(Box::new(Filter::HasType(CardType::Creature))))
    );
    assert_eq!(
        counter("Counter target creature spell.").filter,
        TargetFilter::Spell(Filter::HasType(CardType::Creature))
    );
    assert_eq!(
        counter("Counter target instant or sorcery spell.").filter,
        TargetFilter::Spell(Filter::Or(vec![
            Filter::HasType(CardType::Instant),
            Filter::HasType(CardType::Sorcery),
        ]))
    );
}

#[test]
fn test_invented_for_each_and_where_x() {
    let effects =
        first_spell("Draw a card for each creature you control.", "Sorcery").expect("for each");
    assert_eq!(
        effects,
        vec![Effect::Draw {
            player: PlayerRef::You,
            count: Value::CountMatching(Filter::And(vec![
                Filter::HasType(CardType::Creature),
                Filter::Controller(mtg_ir::filter::TargetController::You),
            ])),
        }]
    );

    let effects = first_spell(
        "Test Card deals X damage to any target, where X is the number of lands you control.",
        "Sorcery",
    )
    .expect("parse where X");
    assert!(matches!(
        &effects[0],
        Effect::DealDamage {
            amount: Value::CountMatching(_),
            ..
        }
    ));

    // X with no "where X is" cannot be evaluated, so it must not silently become zero.
    assert!(first_spell("Draw X cards.", "Sorcery").is_err());
}

#[test]
fn test_invented_leading_for_each_is_recognized_but_unsupported() {
    let err = first_spell("For each opponent, you gain 1 life.", "Sorcery").unwrap_err();
    assert!(matches!(&err, ParseError::Unparsed(span) if span.contains("For each opponent")));
}

#[test]
fn test_invented_tap_and_untap() {
    let effects = first_spell("Tap target creature.", "Instant").expect("parse tap");
    assert!(matches!(effects[0], Effect::Tap { .. }));
    let effects = first_spell("Untap target land.", "Instant").expect("parse untap");
    assert!(matches!(effects[0], Effect::Untap { .. }));
}

#[test]
fn test_invented_hybrid_mana_in_activated_cost() {
    let face = parse_card(
        "Test Engine",
        Some("{2}"),
        "Artifact",
        Some("{R/G}{R/G}, {T}: Draw a card."),
        None,
        None,
    )
    .expect("parse hybrid cost");
    let Ability::Activated { costs, .. } = &face.abilities[0] else {
        panic!("expected an activated ability");
    };
    assert!(matches!(&costs[0], Cost::Mana(mc) if mc.hybrid.len() == 2));
}

#[test]
fn test_invented_token_with_two_colors_subtypes_and_keywords() {
    mtg_text::registry::register_subtype("Zombie");
    mtg_text::registry::register_subtype("Wisp");
    let effects = first_spell(
        "Create a 2/2 black and green Zombie Wisp creature token with flying and haste.",
        "Instant",
    )
    .expect("parse token");
    assert!(matches!(
        &effects[0],
        Effect::CreateToken { colors, subtypes, keywords, .. }
            if colors.len() == 2
                && subtypes == &vec!["Zombie".to_string(), "Wisp".to_string()]
                && keywords.len() == 2
    ));
}

#[test]
fn test_unknown_subtype_word_is_reported_not_guessed() {
    let err = first_spell("Destroy all Qxzvbn.", "Sorcery").unwrap_err();
    assert!(matches!(&err, ParseError::Unparsed(span) if span.contains("Qxzvbn")));
}

#[test]
fn test_every_keyword_on_a_line_is_kept() {
    let face = parse_card(
        "Test Hawk",
        Some("{2}"),
        "Creature - Bird",
        Some("Flying, vigilance, haste"),
        Some("1"),
        Some("1"),
    )
    .expect("parse hawk");
    assert_eq!(face.keywords.len(), 3);
}

#[test]
fn test_loyalty_and_activation_restrictions() {
    let face = mtg_text::parse_card(
        "Test Sage",
        Some("{2}{U}"),
        "Legendary Planeswalker - Test",
        Some("+1: Draw a card.\n-2: ~ deals 2 damage to any target."),
        None,
        None,
        Some("3"),
        None,
    )
    .expect("parse planeswalker");

    assert_eq!(face.loyalty, Some(3));
    assert_eq!(face.abilities.len(), 2);
    match &face.abilities[0] {
        Ability::Activated { costs, .. } => {
            assert_eq!(costs, &vec![Cost::Loyalty(1)]);
        }
        _ => panic!("expected activated ability"),
    }
    match &face.abilities[1] {
        Ability::Activated { costs, .. } => {
            assert_eq!(costs, &vec![Cost::Loyalty(-2)]);
        }
        _ => panic!("expected activated ability"),
    }

    let chronomancer = mtg_text::parse_card(
        "Test Chronomancer",
        Some("{1}{U}"),
        "Creature - Human Wizard",
        Some("{T}: Draw a card. Activate only as a sorcery.\n{1}: Gain 1 life. Activate only once each turn."),
        Some("1"),
        Some("2"),
        None,
        None,
    )
    .expect("parse chronomancer");

    assert_eq!(chronomancer.abilities.len(), 2);
    match &chronomancer.abilities[0] {
        Ability::Activated { restrictions, .. } => {
            assert_eq!(
                restrictions,
                &vec![mtg_ir::ability::ActivationRestriction::SorcerySpeed]
            );
        }
        _ => panic!("expected activated ability"),
    }
    match &chronomancer.abilities[1] {
        Ability::Activated { restrictions, .. } => {
            assert_eq!(
                restrictions,
                &vec![mtg_ir::ability::ActivationRestriction::OncePerTurn]
            );
        }
        _ => panic!("expected activated ability"),
    }
}

#[test]
fn test_triggered_abilities_parsing() {
    // 1. ETB trigger
    let visionary = mtg_text::parse_card(
        "Test Visionary",
        Some("{1}{U}"),
        "Creature - Human Wizard",
        Some("When Test Visionary enters the battlefield, draw a card."),
        Some("1"),
        Some("2"),
        None,
        None,
    )
    .expect("parse visionary");

    assert_eq!(visionary.abilities.len(), 1);
    match &visionary.abilities[0] {
        Ability::Triggered(ta) => {
            assert!(matches!(
                ta.trigger,
                mtg_ir::trigger::Trigger::Event {
                    event: mtg_ir::trigger::EventPattern::ZoneChange { .. },
                    one_or_more: false,
                }
            ));
            assert_eq!(ta.effects.len(), 1);
            assert!(!ta.optional);
            assert!(ta.intervening_if.is_none());
            assert!(ta.limit.is_none());
        }
        _ => panic!("expected triggered ability"),
    }

    // 2. Dies trigger
    let phoenix = mtg_text::parse_card(
        "Test Phoenix",
        Some("{1}{R}"),
        "Creature - Phoenix",
        Some("When Test Phoenix dies, each opponent loses 2 life."),
        Some("2"),
        Some("1"),
        None,
        None,
    )
    .expect("parse phoenix");

    assert_eq!(phoenix.abilities.len(), 1);
    match &phoenix.abilities[0] {
        Ability::Triggered(ta) => {
            assert!(matches!(
                ta.trigger,
                mtg_ir::trigger::Trigger::Event {
                    event: mtg_ir::trigger::EventPattern::Dies { .. },
                    one_or_more: false,
                }
            ));
        }
        _ => panic!("expected triggered ability"),
    }

    // 3. Combat damage trigger with "you may"
    let scout = mtg_text::parse_card(
        "Test Scout",
        Some("{2}{G}"),
        "Creature - Elf Scout",
        Some("Whenever Test Scout deals combat damage to a player, you may draw a card."),
        Some("2"),
        Some("2"),
        None,
        None,
    )
    .expect("parse scout");

    assert_eq!(scout.abilities.len(), 1);
    match &scout.abilities[0] {
        Ability::Triggered(ta) => {
            assert!(matches!(
                ta.trigger,
                mtg_ir::trigger::Trigger::Event {
                    event: mtg_ir::trigger::EventPattern::DealsDamage {
                        combat_only: true,
                        ..
                    },
                    one_or_more: false,
                }
            ));
            assert!(ta.optional);
        }
        _ => panic!("expected triggered ability"),
    }

    // 4. Upkeep trigger with intervening "if"
    let warden = mtg_text::parse_card(
        "Test Warden",
        Some("{2}{W}"),
        "Creature - Human Soldier",
        Some(
            "At the beginning of your upkeep, if you control 3 or more creatures, you gain 1 life.",
        ),
        Some("2"),
        Some("3"),
        None,
        None,
    )
    .expect("parse warden");

    assert_eq!(warden.abilities.len(), 1);
    match &warden.abilities[0] {
        Ability::Triggered(ta) => {
            assert!(matches!(
                ta.trigger,
                mtg_ir::trigger::Trigger::Phase {
                    step: mtg_ir::trigger::StepPattern::BeginningOfUpkeep,
                    ..
                }
            ));
            assert!(matches!(
                ta.intervening_if,
                Some(mtg_ir::trigger::Condition::ControlCount { .. })
            ));
        }
        _ => panic!("expected triggered ability"),
    }

    // 5. Once each turn trigger limit
    let mentor = mtg_text::parse_card(
        "Test Mentor",
        Some("{1}{W}"),
        "Creature - Human Advisor",
        Some("Whenever you cast a creature spell, you gain 1 life. This ability triggers only once each turn."),
        Some("1"),
        Some("3"),
        None,
        None,
    )
    .expect("parse mentor");

    assert_eq!(mentor.abilities.len(), 1);
    match &mentor.abilities[0] {
        Ability::Triggered(ta) => {
            assert!(matches!(
                ta.trigger,
                mtg_ir::trigger::Trigger::Event {
                    event: mtg_ir::trigger::EventPattern::SpellCast { .. },
                    one_or_more: false,
                }
            ));
            assert_eq!(ta.limit, Some(mtg_ir::trigger::TriggerLimit::OnceEachTurn));
        }
        _ => panic!("expected triggered ability"),
    }

    // 6. One or more batch trigger
    let captain = mtg_text::parse_card(
        "Test Captain",
        Some("{3}{R}"),
        "Creature - Goblin Captain",
        Some("Whenever one or more creatures you control attack, you gain 1 life."),
        Some("3"),
        Some("3"),
        None,
        None,
    )
    .expect("parse captain");

    assert_eq!(captain.abilities.len(), 1);
    match &captain.abilities[0] {
        Ability::Triggered(ta) => {
            assert!(matches!(
                ta.trigger,
                mtg_ir::trigger::Trigger::Event {
                    event: mtg_ir::trigger::EventPattern::Attacks { .. },
                    one_or_more: true,
                }
            ));
        }
        _ => panic!("expected triggered ability"),
    }
}

#[test]
fn test_phase4_all_trigger_patterns() {
    // 1. "When ~ enters," (current Oracle wording without "the battlefield")
    let enters_short = mtg_text::parse_card(
        "Test Quick Enters",
        Some("{W}"),
        "Creature - Scout",
        Some("When ~ enters, you gain 1 life."),
        Some("1"),
        Some("1"),
        None,
        None,
    )
    .expect("parse enters short");
    assert!(matches!(
        &enters_short.abilities[0],
        Ability::Triggered(ta) if matches!(ta.trigger, mtg_ir::trigger::Trigger::Event {
            event: mtg_ir::trigger::EventPattern::ZoneChange { to: Some(mtg_ir::zone::ZoneKind::Battlefield), .. },
            ..
        })
    ));

    // 2. "When ~ enters the battlefield," (classic wording)
    let enters_long = mtg_text::parse_card(
        "Test Classic Enters",
        Some("{W}"),
        "Creature - Scout",
        Some("When ~ enters the battlefield, you gain 1 life."),
        Some("1"),
        Some("1"),
        None,
        None,
    )
    .expect("parse enters long");
    assert!(matches!(
        &enters_long.abilities[0],
        Ability::Triggered(ta) if matches!(ta.trigger, mtg_ir::trigger::Trigger::Event {
            event: mtg_ir::trigger::EventPattern::ZoneChange { to: Some(mtg_ir::zone::ZoneKind::Battlefield), .. },
            ..
        })
    ));

    // 3. Delayed trigger: "At the beginning of the next end step, you gain 1 life."
    let delayed = mtg_text::parse_card(
        "Test Delayed Boon",
        Some("{1}{W}"),
        "Instant",
        Some("At the beginning of the next end step, you gain 2 life."),
        None,
        None,
        None,
        None,
    )
    .expect("parse delayed");
    assert!(matches!(
        &delayed.abilities[0],
        Ability::Spell(effects) if matches!(&effects[0], Effect::CreateDelayedTrigger { one_shot: true, until_end_of_turn: false, .. })
    ));

    // 4. Delayed leaves trigger: "When that creature leaves the battlefield, you gain 1 life."
    let leaves_delayed = mtg_text::parse_card(
        "Test Delayed Leaves",
        Some("{1}{U}"),
        "Instant",
        Some("When that creature leaves the battlefield, you gain 3 life."),
        None,
        None,
        None,
        None,
    )
    .expect("parse leaves delayed");
    assert!(matches!(
        &leaves_delayed.abilities[0],
        Ability::Spell(effects) if matches!(&effects[0], Effect::CreateDelayedTrigger { one_shot: true, until_end_of_turn: false, .. })
    ));

    // 5. Duration trigger: "Until end of turn, whenever a creature dies, you gain 1 life."
    let duration_trig = mtg_text::parse_card(
        "Test Mortuary Song",
        Some("{B}"),
        "Instant",
        Some("Until end of turn, whenever a creature dies, you gain 1 life."),
        None,
        None,
        None,
        None,
    )
    .expect("parse duration trig");
    assert!(matches!(
        &duration_trig.abilities[0],
        Ability::Spell(effects) if matches!(&effects[0], Effect::CreateDelayedTrigger { one_shot: false, until_end_of_turn: true, .. })
    ));

    // 6. Granted trigger: "<target> gains '<ability>' until end of turn"
    let grant_trig = mtg_text::parse_card(
        "Test Inspire Valor",
        Some("{1}{R}"),
        "Instant",
        Some("Target creature gains \"Whenever ~ attacks, you gain 1 life\" until end of turn."),
        None,
        None,
        None,
        None,
    )
    .expect("parse granted trig");
    assert!(matches!(
        &grant_trig.abilities[0],
        Ability::Spell(effects) if matches!(&effects[0], Effect::GrantTrigger { until_end_of_turn: true, .. })
    ));

    // 7. Reflexive trigger: "When you do, you gain 1 life."
    let reflexive = mtg_text::parse_card(
        "Test Reflex Act",
        Some("{2}{B}"),
        "Sorcery",
        Some("When you do, you gain 4 life."),
        None,
        None,
        None,
        None,
    )
    .expect("parse reflexive");
    assert!(matches!(
        &reflexive.abilities[0],
        Ability::Spell(effects) if matches!(&effects[0], Effect::ReflexiveTrigger { .. })
    ));

    // 8. Trigger references: "its controller may draw a card"
    let combat_draw = mtg_text::parse_card(
        "Test Combat Boon",
        Some("{1}{G}{U}"),
        "Creature - Sage",
        Some("Whenever a creature deals combat damage to one of your opponents, its controller may draw two cards."),
        Some("1"),
        Some("2"),
        None,
        None,
    )
    .expect("parse combat draw");
    match &combat_draw.abilities[0] {
        Ability::Triggered(ta) => {
            assert!(ta.optional);
            assert!(matches!(
                ta.trigger,
                mtg_ir::trigger::Trigger::Event {
                    event: mtg_ir::trigger::EventPattern::DealsDamage {
                        combat_only: true,
                        target: mtg_ir::trigger::DamageTargetFilter::Player(
                            mtg_ir::trigger::PlayerFilter::Opponent
                        ),
                        ..
                    },
                    ..
                }
            ));
            assert!(matches!(
                &ta.effects[0],
                Effect::Draw {
                    player: PlayerRef::Controller(mtg_ir::obj_ref::ObjRef::Triggering),
                    count: Value::Fixed(q),
                } if *q == Qty::from(2)
            ));
        }
        _ => panic!("expected triggered"),
    }

    // 9. "that much life"
    let that_much = mtg_text::parse_card(
        "Test Echo Life",
        Some("{W}"),
        "Creature - Cleric",
        Some("Whenever you gain life, you gain that much life."),
        Some("1"),
        Some("1"),
        None,
        None,
    )
    .expect("parse echo life");
    match &that_much.abilities[0] {
        Ability::Triggered(ta) => {
            assert!(matches!(
                &ta.effects[0],
                Effect::GainLife {
                    amount: Value::EventAmount,
                    ..
                }
            ));
        }
        _ => panic!("expected triggered"),
    }

    // 10. SpellCast with order & zone, and DrawCard with order
    let second_spell = mtg_text::parse_card(
        "Test Double Burst",
        Some("{1}{R}"),
        "Creature - Goblin",
        Some("Whenever you cast your second spell each turn, you gain 1 life."),
        Some("2"),
        Some("1"),
        None,
        None,
    )
    .expect("parse second spell");
    match &second_spell.abilities[0] {
        Ability::Triggered(ta) => {
            assert!(matches!(
                ta.trigger,
                mtg_ir::trigger::Trigger::Event {
                    event: mtg_ir::trigger::EventPattern::SpellCast { order: Some(2), .. },
                    ..
                }
            ));
        }
        _ => panic!("expected triggered"),
    }

    let second_draw = mtg_text::parse_card(
        "Test Second Wind",
        Some("{1}{U}"),
        "Creature - Bird",
        Some("Whenever you draw your second card each turn, you gain 1 life."),
        Some("1"),
        Some("2"),
        None,
        None,
    )
    .expect("parse second draw");
    match &second_draw.abilities[0] {
        Ability::Triggered(ta) => {
            assert!(matches!(
                ta.trigger,
                mtg_ir::trigger::Trigger::Event {
                    event: mtg_ir::trigger::EventPattern::DrawCard { order: Some(2), .. },
                    ..
                }
            ));
        }
        _ => panic!("expected triggered"),
    }
}

#[test]
fn test_phase4_static_ability_parsing() {
    mtg_text::registry::register_subtype("Plains");
    mtg_text::registry::register_subtype("Beast");

    // 1. Mass pump
    let anthem = mtg_text::parse_card(
        "Test Glorious Anthem",
        Some("{1}{W}{W}"),
        "Enchantment",
        Some("Creatures you control get +1/+1."),
        None,
        None,
        None,
        None,
    )
    .expect("parse anthem");
    match &anthem.abilities[0] {
        Ability::Static(sa) => {
            assert_eq!(
                sa.modifications,
                vec![mtg_ir::continuous::ContinuousModification::ModifyPt {
                    power: 1,
                    toughness: 1
                }]
            );
            assert!(sa.condition.is_none());
        }
        _ => panic!("expected static"),
    }

    // 2. Lord pump (other creatures)
    let lord = mtg_text::parse_card(
        "Test Elven Chief",
        Some("{1}{G}{G}"),
        "Creature - Elf",
        Some("Other creatures you control get +1/+1."),
        Some("2"),
        Some("2"),
        None,
        None,
    )
    .expect("parse lord");
    match &lord.abilities[0] {
        Ability::Static(sa) => {
            assert_eq!(
                sa.modifications,
                vec![mtg_ir::continuous::ContinuousModification::ModifyPt {
                    power: 1,
                    toughness: 1
                }]
            );
            assert!(matches!(
                sa.filter,
                mtg_ir::filter::Filter::And(ref parts) if parts.contains(&mtg_ir::filter::Filter::Not(Box::new(mtg_ir::filter::Filter::SelfRef)))
            ));
        }
        _ => panic!("expected static"),
    }

    // 3. Keyword grant
    let vigilance_grant = mtg_text::parse_card(
        "Test Brave Banner",
        Some("{2}{W}"),
        "Enchantment",
        Some("Creatures you control have vigilance."),
        None,
        None,
        None,
        None,
    )
    .expect("parse banner");
    match &vigilance_grant.abilities[0] {
        Ability::Static(sa) => {
            assert_eq!(
                sa.modifications,
                vec![mtg_ir::continuous::ContinuousModification::AddKeyword(
                    mtg_ir::keyword::KeywordId::Vigilance
                )]
            );
        }
        _ => panic!("expected static"),
    }

    // 4. Condition: you control a Plains
    let conditional_pump = mtg_text::parse_card(
        "Test Plains Charger",
        Some("{1}{W}"),
        "Creature - Human",
        Some("~ gets +2/+2 as long as you control a Plains."),
        Some("1"),
        Some("1"),
        None,
        None,
    )
    .expect("parse conditional pump");
    match &conditional_pump.abilities[0] {
        Ability::Static(sa) => {
            assert_eq!(
                sa.modifications,
                vec![mtg_ir::continuous::ContinuousModification::ModifyPt {
                    power: 2,
                    toughness: 2
                }]
            );
            assert!(matches!(
                sa.condition,
                Some(mtg_ir::trigger::Condition::YouControl(_))
            ));
        }
        _ => panic!("expected static"),
    }

    // 5. Condition: your turn
    let turn_pump = mtg_text::parse_card(
        "Test Sun Fighter",
        Some("{R}"),
        "Creature - Goblin",
        Some("~ gets +1/+1 as long as it's your turn."),
        Some("1"),
        Some("1"),
        None,
        None,
    )
    .expect("parse turn pump");
    match &turn_pump.abilities[0] {
        Ability::Static(sa) => {
            assert_eq!(sa.condition, Some(mtg_ir::trigger::Condition::YourTurn));
        }
        _ => panic!("expected static"),
    }

    // 6. Rules modifications: can't attack, can't block, can't be blocked
    let pacifism_shape = mtg_text::parse_card(
        "Test Peace Ward",
        Some("{1}{W}"),
        "Enchantment - Aura",
        Some("Enchanted creature can't attack or block."),
        None,
        None,
        None,
        None,
    )
    .expect("parse peace ward");
    match &pacifism_shape.abilities[0] {
        Ability::Static(sa) => {
            assert_eq!(
                sa.modifications,
                vec![
                    mtg_ir::continuous::ContinuousModification::CantAttack,
                    mtg_ir::continuous::ContinuousModification::CantBlock
                ]
            );
        }
        _ => panic!("expected static"),
    }

    let unblockable = mtg_text::parse_card(
        "Test Shadow Lurker",
        Some("{U}"),
        "Creature - Rogue",
        Some("~ can't be blocked."),
        Some("1"),
        Some("1"),
        None,
        None,
    )
    .expect("parse unblockable");
    match &unblockable.abilities[0] {
        Ability::Static(sa) => {
            assert_eq!(
                sa.modifications,
                vec![mtg_ir::continuous::ContinuousModification::CantBeBlocked]
            );
        }
        _ => panic!("expected static"),
    }

    // 7. Lose all abilities
    let humility_shape = mtg_text::parse_card(
        "Test Quiet Field",
        Some("{2}{W}{W}"),
        "Enchantment",
        Some("Creatures you control lose all abilities."),
        None,
        None,
        None,
        None,
    )
    .expect("parse quiet field");
    match &humility_shape.abilities[0] {
        Ability::Static(sa) => {
            assert_eq!(
                sa.modifications,
                vec![mtg_ir::continuous::ContinuousModification::LoseAllAbilities]
            );
        }
        _ => panic!("expected static"),
    }

    // 8. CDA
    let cda_beast = mtg_text::parse_card(
        "Test Collective Beast",
        Some("{3}{G}"),
        "Creature - Beast",
        Some("~'s power and toughness are each equal to the number of creatures you control."),
        Some("*"),
        Some("*"),
        None,
        None,
    )
    .expect("parse cda beast");
    match &cda_beast.abilities[0] {
        Ability::Static(sa) => {
            assert!(matches!(
                sa.modifications[0],
                mtg_ir::continuous::ContinuousModification::SetPtCda { .. }
            ));
        }
        _ => panic!("expected static"),
    }
}

#[test]
fn test_phase4_replacement_ability_parsing() {
    // 1. Enters tapped
    let card = mtg_text::parse_card(
        "Test Slumber Stone",
        Some("{1}"),
        "Artifact",
        Some("~ enters the battlefield tapped."),
        None,
        None,
        None,
        None,
    )
    .expect("parse slumber stone");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            assert!(repl.is_self);
            assert!(matches!(
                repl.kind,
                mtg_ir::replacement::ReplacementKind::EntersTapped { filter: None }
            ));
        }
        _ => panic!("expected static"),
    }

    // 2. Enters with counters
    let card = mtg_text::parse_card(
        "Test Sprouting Core",
        Some("{2}{G}"),
        "Creature - Plant",
        Some("~ enters the battlefield with 2 +1/+1 counters."),
        Some("0"),
        Some("0"),
        None,
        None,
    )
    .expect("parse sprouting core");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            assert!(repl.is_self);
            match &repl.kind {
                mtg_ir::replacement::ReplacementKind::EntersWithCounters {
                    counter, count, ..
                } => {
                    assert_eq!(*counter, mtg_ir::obj_ref::CounterKind::P1P1);
                    assert_eq!(*count, mtg_ir::obj_ref::Value::Fixed(Qty::from(2)));
                }
                _ => panic!("expected EntersWithCounters"),
            }
        }
        _ => panic!("expected static"),
    }

    // 3. As enters choose
    let card = mtg_text::parse_card(
        "Test Prism Banner",
        Some("{2}"),
        "Artifact",
        Some("As ~ enters the battlefield, choose a color."),
        None,
        None,
        None,
        None,
    )
    .expect("parse prism banner");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            assert!(repl.is_self);
            assert_eq!(
                repl.kind,
                mtg_ir::replacement::ReplacementKind::AsEntersChoose {
                    choice: mtg_ir::replacement::AsEntersChoice::Color
                }
            );
        }
        _ => panic!("expected static"),
    }

    // 4. If ~ would die, exile it instead
    let card = mtg_text::parse_card(
        "Test Ephemeral Geist",
        Some("{1}{W}"),
        "Creature - Spirit",
        Some("If ~ would die, exile it instead."),
        Some("2"),
        Some("1"),
        None,
        None,
    )
    .expect("parse ephemeral geist");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            assert!(repl.is_self);
            assert_eq!(
                repl.kind,
                mtg_ir::replacement::ReplacementKind::ZoneChange {
                    filter: None,
                    from: Some(mtg_ir::zone::ZoneKind::Battlefield),
                    to: mtg_ir::zone::ZoneKind::Graveyard,
                    replacement_to: mtg_ir::zone::ZoneKind::Exile,
                    delayed: None,
                }
            );
        }
        _ => panic!("expected static"),
    }

    // 5. If a creature would die, exile it instead
    let card = mtg_text::parse_card(
        "Test Void Ward",
        Some("{2}{W}"),
        "Enchantment",
        Some("If a creature would die, exile it instead."),
        None,
        None,
        None,
        None,
    )
    .expect("parse void ward");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            assert!(!repl.is_self);
            assert!(matches!(
                repl.kind,
                mtg_ir::replacement::ReplacementKind::ZoneChange {
                    filter: Some(_),
                    from: Some(mtg_ir::zone::ZoneKind::Battlefield),
                    to: mtg_ir::zone::ZoneKind::Graveyard,
                    replacement_to: mtg_ir::zone::ZoneKind::Exile,
                    delayed: None,
                }
            ));
        }
        _ => panic!("expected static"),
    }

    // 6. If a card would be put into a graveyard from anywhere, exile it instead
    let card = mtg_text::parse_card(
        "Test Complete Void",
        Some("{1}{W}"),
        "Enchantment",
        Some("If a card would be put into a graveyard from anywhere, exile it instead."),
        None,
        None,
        None,
        None,
    )
    .expect("parse complete void");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            assert!(!repl.is_self);
            assert_eq!(
                repl.kind,
                mtg_ir::replacement::ReplacementKind::ZoneChange {
                    filter: None,
                    from: None,
                    to: mtg_ir::zone::ZoneKind::Graveyard,
                    replacement_to: mtg_ir::zone::ZoneKind::Exile,
                    delayed: None,
                }
            );
        }
        _ => panic!("expected static"),
    }

    // 7. If you would draw a card during your draw step, skip that draw instead
    let card = mtg_text::parse_card(
        "Test Stagnant Pool",
        Some("{2}{U}"),
        "Enchantment",
        Some("If you would draw a card during your draw step, skip that draw instead."),
        None,
        None,
        None,
        None,
    )
    .expect("parse stagnant pool");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            assert!(!repl.is_self);
            assert_eq!(
                repl.kind,
                mtg_ir::replacement::ReplacementKind::Draw {
                    player: mtg_ir::trigger::PlayerFilter::You,
                    step: Some(mtg_ir::trigger::StepPattern::BeginningOfDraw),
                    action: mtg_ir::replacement::DrawReplacementAction::Skip,
                }
            );
        }
        _ => panic!("expected static"),
    }

    // 8. If you would draw a card, exile the top card of your library instead
    let card = mtg_text::parse_card(
        "Test Thought Sifter",
        Some("{1}{U}"),
        "Artifact",
        Some("If you would draw a card, exile the top card of your library instead."),
        None,
        None,
        None,
        None,
    )
    .expect("parse thought sifter");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            assert_eq!(
                repl.kind,
                mtg_ir::replacement::ReplacementKind::Draw {
                    player: mtg_ir::trigger::PlayerFilter::You,
                    step: None,
                    action: mtg_ir::replacement::DrawReplacementAction::ExileTopCard,
                }
            );
        }
        _ => panic!("expected static"),
    }

    // 9. If a source would deal damage to ~, it deals double that damage instead
    let card = mtg_text::parse_card(
        "Test Fragile Giant",
        Some("{3}{R}"),
        "Creature - Giant",
        Some("If a source would deal damage to ~, it deals double that damage instead."),
        Some("5"),
        Some("5"),
        None,
        None,
    )
    .expect("parse fragile giant");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            assert!(repl.is_self);
            assert_eq!(
                repl.kind,
                mtg_ir::replacement::ReplacementKind::Damage {
                    source_filter: None,
                    target_filter: None,
                    is_combat: None,
                    modification: mtg_ir::replacement::DamageModification::Double,
                }
            );
        }
        _ => panic!("expected static"),
    }

    // 10. If one or more tokens would be created, twice that many tokens are created instead
    let card = mtg_text::parse_card(
        "Test Multiplier Matrix",
        Some("{4}{G}"),
        "Enchantment",
        Some("If one or more tokens would be created, twice that many tokens are created instead."),
        None,
        None,
        None,
        None,
    )
    .expect("parse multiplier matrix");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            assert_eq!(
                repl.kind,
                mtg_ir::replacement::ReplacementKind::TokenCreation {
                    player: mtg_ir::trigger::PlayerFilter::You,
                    multiplier: 2,
                }
            );
        }
        _ => panic!("expected static"),
    }

    // 11. If you would gain life, you gain that much life plus 5 instead
    let card = mtg_text::parse_card(
        "Test Vitality Font",
        Some("{1}{W}"),
        "Artifact",
        Some("If you would gain life, you gain that much life plus 5 instead."),
        None,
        None,
        None,
        None,
    )
    .expect("parse vitality font");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            assert_eq!(
                repl.kind,
                mtg_ir::replacement::ReplacementKind::LifeGain {
                    player: mtg_ir::trigger::PlayerFilter::You,
                    modification: mtg_ir::replacement::LifeGainModification::Add(
                        mtg_ir::obj_ref::Value::Fixed(Qty::from(5))
                    ),
                }
            );
        }
        _ => panic!("expected static"),
    }

    // 12. Damage can't be prevented
    let card = mtg_text::parse_card(
        "Test Unstoppable Surge",
        Some("{2}{R}"),
        "Enchantment",
        Some("Damage can't be prevented."),
        None,
        None,
        None,
        None,
    )
    .expect("parse unstoppable surge");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            assert_eq!(
                repl.kind,
                mtg_ir::replacement::ReplacementKind::DamageCantBePrevented
            );
        }
        _ => panic!("expected static"),
    }

    // 13. Prevent all combat damage dealt this turn
    let card = mtg_text::parse_card(
        "Test Peaceful Fog",
        Some("{1}{G}"),
        "Instant",
        Some("Prevent all combat damage dealt this turn."),
        None,
        None,
        None,
        None,
    )
    .expect("parse peaceful fog");
    match &card.abilities[0] {
        Ability::Spell(effects) => match &effects[0] {
            mtg_ir::Effect::CreateReplacement {
                replacement,
                duration,
            } => {
                assert_eq!(
                    *duration,
                    mtg_ir::continuous::EffectDuration::UntilEndOfTurn
                );
                assert_eq!(
                    replacement.kind,
                    mtg_ir::replacement::ReplacementKind::Damage {
                        source_filter: None,
                        target_filter: None,
                        is_combat: Some(true),
                        modification: mtg_ir::replacement::DamageModification::PreventAll,
                    }
                );
            }
            _ => panic!("expected CreateReplacement"),
        },
        _ => panic!("expected spell"),
    }

    // 14. Prevent the next 7 damage that would be dealt to you this turn
    let card = mtg_text::parse_card(
        "Test Shielding Light",
        Some("{W}"),
        "Instant",
        Some("Prevent the next 7 damage that would be dealt to you this turn."),
        None,
        None,
        None,
        None,
    )
    .expect("parse shielding light");
    match &card.abilities[0] {
        Ability::Spell(effects) => match &effects[0] {
            mtg_ir::Effect::CreateReplacement {
                replacement,
                duration,
            } => {
                assert_eq!(
                    *duration,
                    mtg_ir::continuous::EffectDuration::UntilEndOfTurn
                );
                match &replacement.kind {
                    mtg_ir::replacement::ReplacementKind::Damage {
                        modification: mtg_ir::replacement::DamageModification::PreventNext(val),
                        target_filter: Some(mtg_ir::DamageTargetFilter::Player(_)),
                        ..
                    } => {
                        assert_eq!(*val, mtg_ir::obj_ref::Value::Fixed(Qty::from(7)));
                    }
                    _ => panic!("expected PreventNext on the player"),
                }
            }
            _ => panic!("expected CreateReplacement"),
        },
        _ => panic!("expected spell"),
    }

    // A shield for a chosen creature would hit every matching creature, so it is rejected.
    assert!(
        mtg_text::parse_card(
            "Test Shielding Light",
            Some("{W}"),
            "Instant",
            Some("Prevent the next 7 damage that would be dealt to target creature this turn."),
            None,
            None,
            None,
            None,
        )
        .is_err()
    );
}

#[test]
fn test_phase4_copy_effects_parsing() {
    // 1. Create a token that's a copy of target artifact creature
    let card = mtg_text::parse_card(
        "Test Mirror Essence",
        Some("{2}{U}"),
        "Sorcery",
        Some("Create a token that's a copy of target artifact creature."),
        None,
        None,
        None,
        None,
    )
    .expect("parse mirror essence");
    match &card.abilities[0] {
        Ability::Spell(effects) => match &effects[0] {
            mtg_ir::Effect::CreateTokenCopy {
                count, exceptions, ..
            } => {
                assert_eq!(*count, mtg_ir::obj_ref::Value::Fixed(Qty::ONE));
                assert!(exceptions.is_empty());
            }
            _ => panic!("expected CreateTokenCopy"),
        },
        _ => panic!("expected spell"),
    }

    // 2. Create two tokens that are copies of target creature, except it has haste
    let card = mtg_text::parse_card(
        "Test Twin Spark",
        Some("{3}{R}"),
        "Sorcery",
        Some("Create two tokens that are copies of target creature, except it has haste."),
        None,
        None,
        None,
        None,
    )
    .expect("parse twin spark");
    match &card.abilities[0] {
        Ability::Spell(effects) => match &effects[0] {
            mtg_ir::Effect::CreateTokenCopy {
                count, exceptions, ..
            } => {
                assert_eq!(*count, mtg_ir::obj_ref::Value::Fixed(Qty::from(2)));
                assert_eq!(
                    *exceptions,
                    vec![mtg_ir::continuous::ContinuousModification::AddKeyword(
                        mtg_ir::KeywordId::Haste
                    )]
                );
            }
            _ => panic!("expected CreateTokenCopy with haste"),
        },
        _ => panic!("expected spell"),
    }

    // 3. You may have ~ enter the battlefield as a copy of any creature on the battlefield
    let card = mtg_text::parse_card(
        "Test Shape Shifter",
        Some("{3}{U}"),
        "Creature",
        Some("You may have ~ enter the battlefield as a copy of any creature on the battlefield."),
        Some("0"),
        Some("0"),
        None,
        None,
    )
    .expect("parse shape shifter");
    match &card.abilities[0] {
        Ability::Static(sa) => {
            let repl = sa.replacement.as_ref().expect("replacement");
            match &repl.kind {
                mtg_ir::replacement::ReplacementKind::EntersAsCopy { exceptions, .. } => {
                    assert!(exceptions.is_empty());
                }
                _ => panic!("expected EntersAsCopy"),
            }
        }
        _ => panic!("expected static"),
    }

    // 4. Copy target instant or sorcery spell. You may choose new targets for the copy.
    let card = mtg_text::parse_card(
        "Test Dual Cast",
        Some("{R}{R}"),
        "Instant",
        Some("Copy target instant or sorcery spell. You may choose new targets for the copy."),
        None,
        None,
        None,
        None,
    )
    .expect("parse dual cast");
    match &card.abilities[0] {
        Ability::Spell(effects) => match &effects[0] {
            mtg_ir::Effect::CopySpell {
                choose_new_targets, ..
            } => {
                assert!(*choose_new_targets);
            }
            _ => panic!("expected CopySpell"),
        },
        _ => panic!("expected spell"),
    }

    // 5. Copy target activated or triggered ability. You may choose new targets for the copy.
    let card = mtg_text::parse_card(
        "Test Echo Wave",
        Some("{1}{U}"),
        "Instant",
        Some(
            "Copy target activated or triggered ability. You may choose new targets for the copy.",
        ),
        None,
        None,
        None,
        None,
    )
    .expect("parse echo wave");
    match &card.abilities[0] {
        Ability::Spell(effects) => match &effects[0] {
            mtg_ir::Effect::CopyAbility {
                choose_new_targets, ..
            } => {
                assert!(*choose_new_targets);
            }
            _ => panic!("expected CopyAbility"),
        },
        _ => panic!("expected spell"),
    }
}

#[test]
fn test_phase4_m7_mechanics_parsing() {
    use mtg_ir::continuous::{ContinuousModification, EffectDuration};
    use mtg_ir::effect::Affected;
    use mtg_ir::{Cost, EventPattern, Trigger};

    // 1. Aura: Enchant creature
    let card = mtg_text::parse_card(
        "Test Holy Armor",
        Some("{W}"),
        "Enchantment - Aura",
        Some("Enchant creature"),
        None,
        None,
        None,
        None,
    )
    .expect("parse aura");
    assert_eq!(
        card.enchant_filter,
        Some(Filter::HasType(CardType::Creature))
    );

    // 2. Equipment: Equip {2}
    let card = mtg_text::parse_card(
        "Test Blade",
        Some("{1}"),
        "Artifact - Equipment",
        Some("Equip {2}"),
        None,
        None,
        None,
        None,
    )
    .expect("parse equip");
    match &card.abilities[0] {
        Ability::Activated { costs, effects, .. } => {
            assert_eq!(
                costs[0],
                Cost::Mana(mtg_ir::mana::ManaCost {
                    generic: 2,
                    ..Default::default()
                })
            );
            match &effects[0] {
                Effect::Attach { .. } => {}
                _ => panic!("expected Effect::Attach"),
            }
        }
        _ => panic!("expected activated ability"),
    }

    // 3. Vehicle: Crew 2
    let card = mtg_text::parse_card(
        "Test Skyship",
        Some("{3}"),
        "Artifact - Vehicle",
        Some("Crew 2"),
        Some("4"),
        Some("4"),
        None,
        None,
    )
    .expect("parse vehicle");
    match &card.abilities[0] {
        Ability::Activated { costs, effects, .. } => {
            assert_eq!(costs[0], Cost::Crew(2));
            assert_eq!(
                effects[0],
                Effect::Continuous {
                    affected: Affected::Ref(ObjRef::Source),
                    modifications: vec![ContinuousModification::AddType(CardType::Creature)],
                    duration: EffectDuration::UntilEndOfTurn,
                }
            );
        }
        _ => panic!("expected activated ability"),
    }

    // 4. Saga: I, II - Draw a card.
    let card = mtg_text::parse_card(
        "Test Tale",
        Some("{1}{U}"),
        "Enchantment - Saga",
        Some("I, II - Draw a card."),
        None,
        None,
        None,
        None,
    )
    .expect("parse saga");
    assert_eq!(card.abilities.len(), 2);
    match &card.abilities[0] {
        Ability::Triggered(t) => match &t.trigger {
            Trigger::Event {
                event: EventPattern::SagaChapter { chapter, .. },
                ..
            } => {
                assert_eq!(*chapter, Some(1));
            }
            _ => panic!("expected SagaChapter"),
        },
        _ => panic!("expected triggered"),
    }
    match &card.abilities[1] {
        Ability::Triggered(t) => match &t.trigger {
            Trigger::Event {
                event: EventPattern::SagaChapter { chapter, .. },
                ..
            } => {
                assert_eq!(*chapter, Some(2));
            }
            _ => panic!("expected SagaChapter"),
        },
        _ => panic!("expected triggered"),
    }

    // 5. Battle: When ~ is defeated, draw a card.
    let card = mtg_text::parse_card(
        "Test Siege",
        Some("{2}{R}"),
        "Battle - Siege",
        Some("When ~ is defeated, draw a card."),
        None,
        None,
        None,
        Some("4"),
    )
    .expect("parse battle");
    match &card.abilities[0] {
        Ability::Triggered(t) => match &t.trigger {
            Trigger::Event {
                event: EventPattern::BattleDefeated { .. },
                ..
            } => {}
            _ => panic!("expected BattleDefeated"),
        },
        _ => panic!("expected triggered"),
    }
}

#[test]
fn test_invented_modal_spell() {
    let card = parse_card(
        "Test Charm",
        Some("{1}{U}"),
        "Instant",
        Some("Choose one -\n* Draw a card.\n* Gain 3 life."),
        None,
        None,
    )
    .expect("parse modal spell");

    match &card.abilities[0] {
        Ability::Spell(effs) => match &effs[0] {
            Effect::Modal(modes) => {
                assert_eq!(modes.selection, mtg_ir::mode::ModeSelection::Exact(1));
                assert_eq!(modes.modes.len(), 2);
            }
            _ => panic!("expected modal effect"),
        },
        _ => panic!("expected spell ability"),
    }
}

#[test]
fn test_invented_kicker_and_flashback() {
    let card = parse_card(
        "Test Burst",
        Some("{R}"),
        "Instant",
        Some("Kicker {2}.\nFlashback {1}{R}.\nDeal 2 damage to any target."),
        None,
        None,
    )
    .expect("parse kicker and flashback");

    assert!(
        card.additional_costs
            .iter()
            .any(|c| matches!(c, Cost::Kicker(_)))
    );
    assert!(
        card.alternative_costs
            .iter()
            .any(|c| matches!(c, Cost::Flashback(_)))
    );
}

#[test]
fn test_invented_additional_costs() {
    let card = parse_card(
        "Test Altar",
        Some("{1}{B}"),
        "Sorcery",
        Some("As an additional cost to cast ~, sacrifice a creature.\nDraw two cards."),
        None,
        None,
    )
    .expect("parse sacrifice additional cost");

    assert!(
        card.additional_costs
            .iter()
            .any(|c| matches!(c, Cost::Sacrifice { .. }))
    );
}

#[test]
fn test_invented_cost_reduction_and_increase() {
    let card_red = parse_card(
        "Test Medallion",
        Some("{2}"),
        "Artifact",
        Some("Spells you cast cost {1} less to cast."),
        None,
        None,
    )
    .expect("parse cost reduction");

    match &card_red.abilities[0] {
        Ability::Static(sa) => {
            assert!(sa.modifications.iter().any(|m| matches!(
                m,
                mtg_ir::continuous::ContinuousModification::CostReduction(_)
            )));
        }
        _ => panic!("expected static ability"),
    }

    let card_inc = parse_card(
        "Test Tax",
        Some("{2}"),
        "Artifact",
        Some("Spells you cast cost {1} more to cast."),
        None,
        None,
    )
    .expect("parse cost increase");

    match &card_inc.abilities[0] {
        Ability::Static(sa) => {
            assert!(sa.modifications.iter().any(|m| matches!(
                m,
                mtg_ir::continuous::ContinuousModification::CostIncrease(_)
            )));
        }
        _ => panic!("expected static ability"),
    }
}

#[test]
fn test_phase4_m9_control_and_per_opponent_parsing() {
    let card_threaten = parse_card(
        "Test Rebel Seizure",
        Some("{2}{R}"),
        "Sorcery",
        Some("Gain control of target creature with mana value 7 or less until end of turn."),
        None,
        None,
    )
    .expect("parse threaten");

    match &card_threaten.abilities[0] {
        Ability::Spell(effects) => {
            assert!(matches!(
                &effects[0],
                Effect::Continuous {
                    duration: mtg_ir::continuous::EffectDuration::UntilEndOfTurn,
                    ..
                }
            ));
        }
        _ => panic!("expected spell ability"),
    }

    let card_aura = parse_card(
        "Test Will Seizure",
        Some("{3}{U}{U}"),
        "Enchantment - Aura",
        Some("Enchant creature\nYou control enchanted creature."),
        None,
        None,
    )
    .expect("parse will seizure");

    assert!(card_aura.abilities.iter().any(|ab| match ab {
        Ability::Static(sa) => sa.modifications.iter().any(|m| matches!(
            m,
            mtg_ir::continuous::ContinuousModification::ChangeController(_)
        )),
        _ => false,
    }));

    let card_per_opp = parse_card(
        "Test Opponent Purge",
        Some("{3}{B}{B}"),
        "Sorcery",
        Some("For each opponent, destroy target creature that player controls."),
        None,
        None,
    )
    .expect("parse per opponent purge");

    match &card_per_opp.abilities[0] {
        Ability::Spell(effects) => match &effects[0] {
            Effect::Destroy {
                target: mtg_ir::effect::Affected::Target(spec),
            } => {
                assert!(matches!(&spec.filter, TargetFilter::PerOpponent(_)));
            }
            _ => panic!("expected destroy effect with per opponent target"),
        },
        _ => panic!("expected spell ability"),
    }
}

#[test]
fn test_invented_prototype_card() {
    let faces = mtg_text::parse_card_faces(
        "Test Prototype Automaton",
        Some("{7}"),
        "Artifact Creature - Construct",
        Some("Prototype {2}{G} - 3/3\nVigilance"),
        Some("7"),
        Some("7"),
        None,
        None,
    )
    .expect("parse prototype card faces");

    assert_eq!(faces.len(), 2);
    let base = &faces[0];
    assert_eq!(base.name, "Test Prototype Automaton");
    assert_eq!(base.power, Some(7));
    assert_eq!(base.toughness, Some(7));
    assert!(base.keywords.contains(&KeywordId::Vigilance));

    let proto = &faces[1];
    assert_eq!(proto.name, "Test Prototype Automaton (Prototype)");
    assert_eq!(
        proto.mana_cost,
        Some(ManaCost {
            generic: 2,
            green: 1,
            ..Default::default()
        })
    );
    assert_eq!(proto.power, Some(3));
    assert_eq!(proto.toughness, Some(3));
    assert!(proto.keywords.contains(&KeywordId::Vigilance));
}

#[test]
fn test_keyword_cost_after_a_dash_is_not_a_flavor_word() {
    let faces = mtg_text::parse_card_faces(
        "Test Tithe Blade",
        Some("{1}"),
        "Artifact - Equipment",
        Some("Equip - {2}, Pay 2 life."),
        None,
        None,
        None,
        None,
    )
    .expect("parse equipment");
    assert!(
        matches!(
            faces[0].abilities.as_slice(),
            [Ability::Activated { costs, .. }] if costs.len() == 2
        ),
        "{:?}",
        faces[0].abilities
    );
}

#[test]
fn test_keyword_word_before_a_dash_is_not_a_flavor_word() {
    // These keywords add rules to the ability after the dash, so it must not be read without them.
    for text in [
        "Boast - {1}: Draw a card.",
        "Exhaust - {1}: Draw a card.",
        "Power-up - {1}: Draw a card.",
        "Forecast - {1}: Draw a card.",
        "Max speed - {1}: Draw a card.",
    ] {
        let faces = mtg_text::parse_card_faces(
            "Test Keyword Bearer",
            Some("{1}"),
            "Artifact",
            Some(text),
            None,
            None,
            None,
            None,
        );
        assert!(faces.is_err(), "{text} was read without its keyword");
    }
}

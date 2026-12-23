use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::{Filter, SubtypeBatchKind};
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::{Color, ManaColor, ManaCost};
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::{CounterKind, ObjProperty, ObjRef, PlayerRef, Value};
use mtg_ir::qty::Qty;
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::{Ability, CardFace};

#[test]
fn test_filter_outlaw_and_non_outlaw() {
    let non_outlaw_creature_filter = Filter::And(vec![
        Filter::HasType(CardType::Creature),
        Filter::Not(Box::new(Filter::SubtypeBatch(SubtypeBatchKind::Outlaw))),
    ]);

    assert_eq!(
        non_outlaw_creature_filter.matches_static(
            &[CardType::Creature],
            &[],
            &["Bear".to_string()],
            &[Color::Green],
            false,
            true
        ),
        Some(true)
    );

    assert_eq!(
        non_outlaw_creature_filter.matches_static(
            &[CardType::Creature],
            &[],
            &["Rogue".to_string()],
            &[Color::Black],
            false,
            true
        ),
        Some(false)
    );
}

#[test]
fn test_filter_the_engine_must_judge_stays_unknown_under_not() {
    let judge =
        |filter: Filter| filter.matches_static(&[CardType::Creature], &[], &[], &[], false, true);
    let attacking = || Box::new(Filter::Attacking);

    assert_eq!(judge(Filter::Not(attacking())), None);
    assert_eq!(
        judge(Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::Not(attacking()),
        ])),
        None
    );
    assert_eq!(
        judge(Filter::And(vec![
            Filter::HasType(CardType::Land),
            Filter::Not(attacking()),
        ])),
        Some(false)
    );
    assert_eq!(
        judge(Filter::Or(vec![
            Filter::HasType(CardType::Creature),
            Filter::Not(attacking()),
        ])),
        Some(true)
    );
}

#[test]
fn test_mana_cost_and_colors() {
    let cost = ManaCost {
        generic: 2,
        white: 1,
        blue: 0,
        black: 0,
        red: 2,
        green: 0,
        colorless: 0,
        ..Default::default()
    };
    assert_eq!(cost.mana_value(), 5);
    assert_eq!(cost.colors(), vec![Color::White, Color::Red]);
    assert_eq!(cost.to_string(), "{2}{W}{R}{R}");
}

#[test]
fn test_keywords_and_rules() {
    assert_eq!(KeywordId::FirstStrike.rule_number(), "702.7");
    assert_eq!(KeywordId::Trample.rule_number(), "702.19");
    assert_eq!(
        KeywordId::from_name("first strike"),
        Some(KeywordId::FirstStrike)
    );
    assert_eq!(KeywordId::from_name("Trample"), Some(KeywordId::Trample));
}

#[test]
fn test_swords_shape_ir() {
    let effects = [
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
    ];
    assert_eq!(effects.len(), 2);
}

#[test]
fn test_beast_within_shape_ir() {
    let effects = [
        Effect::Destroy {
            target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(Filter::And(
                vec![],
            )))),
            cant_be_regenerated: false,
        },
        Effect::CreateToken {
            count: Value::Fixed(Qty::ONE),
            power: 3,
            toughness: 3,
            colors: vec![Color::Green],
            subtypes: vec!["Beast".to_string()],
            card_types: vec![],
            keywords: vec![],
            abilities: vec![],
            player: PlayerRef::Controller(ObjRef::Target(0)),
            name: None,
            supertypes: Vec::new(),
        },
    ];
    assert_eq!(effects.len(), 2);
}

#[test]
fn test_bane_of_progress_shape_ir() {
    let effects = [
        Effect::Destroy {
            target: Affected::Filtered(Filter::Or(vec![
                Filter::HasType(CardType::Artifact),
                Filter::HasType(CardType::Enchantment),
            ])),
            cant_be_regenerated: false,
        },
        Effect::PutCounters {
            target: mtg_ir::effect::Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                Filter::And(vec![]),
            ))),
            counter: CounterKind::P1P1,
            count: Value::Count(ObjRef::Result(0)),
        },
    ];
    assert_eq!(effects.len(), 2);
}

#[test]
fn test_non_power_property_ir() {
    let draw_eff = Effect::Draw {
        count: Value::Property {
            of: ObjRef::Result(0),
            prop: ObjProperty::ManaValue,
        },
        player: PlayerRef::You,
    };
    assert!(matches!(draw_eff, Effect::Draw { .. }));

    let damage_eff = Effect::DealDamage {
        target: mtg_ir::effect::Affected::Target(TargetSpec::single(TargetFilter::AnyTarget)),
        amount: Value::Property {
            of: ObjRef::Target(0),
            prop: ObjProperty::Toughness,
        },
    };
    assert!(matches!(damage_eff, Effect::DealDamage { .. }));
}

#[test]
fn test_mana_production_and_cost_ir() {
    let ritual_eff = Effect::AddMana {
        player: PlayerRef::You,
        mana: ManaProduction::Fixed(ManaCost {
            black: 3,
            ..Default::default()
        }),
    };

    let petal_ab = Ability::Activated {
        costs: vec![Cost::Tap, Cost::SacrificeSelf],
        effects: vec![Effect::AddMana {
            player: PlayerRef::You,
            mana: ManaProduction::any_combination(Value::Fixed(Qty::ONE), ManaColor::FIVE.to_vec()),
        }],
        is_mana_ability: true,
        restrictions: vec![],
        keyword: None,
    };

    let face = CardFace {
        name: "Test Petal".to_string(),
        card_types: vec![CardType::Artifact],
        abilities: vec![petal_ab],
        ..Default::default()
    };

    let json = serde_json::to_string(&face).expect("serialize");
    let deserialized: CardFace = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(face, deserialized);
    assert!(matches!(ritual_eff, Effect::AddMana { .. }));
}

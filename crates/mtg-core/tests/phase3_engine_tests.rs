use mtg_core::combat::{CombatantInfo, assign_combat_damage};
use mtg_core::keywords::{
    can_attack, can_block, has_deathtouch, has_first_strike_damage, has_lifelink,
    has_regular_combat_damage, has_trample, is_indestructible, min_blockers, taps_on_attack,
};
use mtg_core::{CardCatalog, CardDef, CardType, GroupId, ManaPool, Qty, SimpleCatalog};
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::{ManaColor, ManaCost};
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::{Ability, CardFace};
use std::sync::Arc;

fn test_catalog() -> Arc<SimpleCatalog> {
    let mut cat = SimpleCatalog::new();

    // 1. Invented zap spell: {R} deals 3 damage to any target
    cat.add(CardDef::from_face(
        "test-zap",
        CardFace {
            name: "Test Zap".to_string(),
            card_types: vec![CardType::Instant],
            mana_cost: Some(ManaCost {
                generic: 0,
                red: 1,
                ..Default::default()
            }),
            abilities: vec![Ability::Spell(vec![Effect::DealDamage {
                target: TargetSpec {
                    filter: TargetFilter::AnyTarget,
                    count: 1,
                },
                amount: Value::Fixed(Qty::from(3)),
            }])],
            ..Default::default()
        },
    ));

    // 2. Invented creature: 2/2 for {1}{G}
    cat.add(CardDef::from_face(
        "test-bear",
        CardFace {
            name: "Test Bear".to_string(),
            card_types: vec![CardType::Creature],
            mana_cost: Some(ManaCost {
                generic: 1,
                green: 1,
                ..Default::default()
            }),
            power: Some(2),
            toughness: Some(2),
            ..Default::default()
        },
    ));

    // 3. Invented mountain land
    cat.add(CardDef::from_face(
        "test-mountain",
        CardFace {
            name: "Test Mountain".to_string(),
            card_types: vec![CardType::Land],
            subtypes: vec!["Mountain".to_string()],
            abilities: vec![Ability::Activated {
                costs: vec![Cost::Tap],
                effects: vec![Effect::AddMana {
                    player: PlayerRef::You,
                    mana: ManaProduction::Fixed(ManaCost {
                        red: 1,
                        ..Default::default()
                    }),
                }],
                is_mana_ability: true,
            }],
            ..Default::default()
        },
    ));

    // 4. Invented petal artifact: {T}, Sacrifice: Add one mana of any color
    cat.add(CardDef::from_face(
        "test-petal",
        CardFace {
            name: "Test Petal".to_string(),
            card_types: vec![CardType::Artifact],
            mana_cost: Some(ManaCost::default()),
            abilities: vec![Ability::Activated {
                costs: vec![Cost::Tap, Cost::SacrificeSelf],
                effects: vec![Effect::AddMana {
                    player: PlayerRef::You,
                    mana: ManaProduction::same_color(
                        Value::Fixed(Qty::ONE),
                        ManaColor::FIVE.to_vec(),
                    ),
                }],
                is_mana_ability: true,
            }],
            ..Default::default()
        },
    ));

    Arc::new(cat)
}

#[test]
fn test_catalog_setup() {
    let cat = test_catalog();
    assert!(cat.get("test-zap").is_some());
    assert!(cat.get("test-bear").is_some());
    assert!(cat.get("test-mountain").is_some());
    assert!(cat.get("test-petal").is_some());
}

#[test]
fn test_mana_pool_basic_operations() {
    let mut pool = ManaPool::new();
    assert_eq!(pool.total(), Qty::ZERO);

    pool.add(ManaColor::Red, &Qty::from(2));
    pool.add(ManaColor::Green, &Qty::from(1));
    assert_eq!(pool.total(), Qty::from(3));

    let cost_r = ManaCost {
        red: 1,
        ..Default::default()
    };
    assert!(pool.can_pay(&cost_r));

    let cost_generic = ManaCost {
        generic: 2,
        ..Default::default()
    };
    assert!(pool.can_pay(&cost_generic));

    let cost_too_much = ManaCost {
        blue: 1,
        ..Default::default()
    };
    assert!(!pool.can_pay(&cost_too_much));

    assert!(pool.pay(&cost_r));
    assert_eq!(pool.red, Qty::from(1));
    assert_eq!(pool.green, Qty::from(1));

    pool.empty();
    assert_eq!(pool.total(), Qty::ZERO);
}

#[test]
fn test_combat_damage_assignment_trample_and_deathtouch() {
    // Attacker: 5/5 with Trample and Deathtouch
    let attacker = CombatantInfo {
        group_id: GroupId(1),
        qty: mtg_core::Qty::ONE,
        power: 5,
        toughness: 5,
        keywords: vec![KeywordId::Trample, KeywordId::Deathtouch],
        marked_damage: 0,
    };

    // Blocker: 3/3
    let blocker = CombatantInfo {
        group_id: GroupId(2),
        qty: mtg_core::Qty::ONE,
        power: 3,
        toughness: 3,
        keywords: Vec::new(),
        marked_damage: 0,
    };

    let events = assign_combat_damage(&[attacker], &[(GroupId(1), vec![blocker])], &[1], false);
    // Rule 702.2c (Deathtouch) + 702.19b (Trample) + 510.1c (Blocker damage):
    // Event 0: Attacker deals 1 lethal damage to blocker (deathtouch makes 1 lethal)
    // Event 1: Attacker tramples remaining 4 damage to player
    // Event 2: Blocker deals 3 damage to attacker
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].amount, Qty::from(1));
    assert_eq!(events[1].amount, Qty::from(4));
    assert_eq!(events[2].amount, Qty::from(3));
}

#[test]
fn test_keyword_helpers() {
    let kws = vec![
        KeywordId::Flying,
        KeywordId::Lifelink,
        KeywordId::FirstStrike,
    ];
    assert!(has_lifelink(&kws));
    assert!(has_first_strike_damage(&kws));
    assert!(!has_regular_combat_damage(&kws));
    assert!(!has_trample(&kws));
    assert!(!has_deathtouch(&kws));
    assert!(!is_indestructible(&kws));
    assert!(taps_on_attack(&kws));

    // Rule 509.1b: creature with flying can only be blocked by flying or reach
    assert!(can_block(&kws, &[KeywordId::Flying]));
    assert!(can_block(&kws, &[KeywordId::Reach]));
    assert!(!can_block(&kws, &[]));

    // Rule 509.1c: creature with menace can't be blocked except by 2 or more
    let menace_kws = vec![KeywordId::Menace];
    assert_eq!(min_blockers(&menace_kws), 2);
    assert_eq!(min_blockers(&[]), 1);

    // Rule 702.10b: summoning sick creature cannot attack without haste
    assert!(!can_attack(true, &[]));
    assert!(can_attack(true, &[KeywordId::Haste]));
    assert!(can_attack(false, &[]));
}

#[test]
fn test_equal_groups_merge_after_a_step_changes_their_state() {
    use mtg_core::{Group, ObjectState, PlayerId, UnorderedZone};

    let mut zone = UnorderedZone::new();
    let mut tapped = ObjectState::new_card("test-bear", PlayerId(0));
    tapped.tapped = true;
    let untapped = ObjectState::new_card("test-bear", PlayerId(0));

    // Two groups of the same kind that differ only by being tapped, plus one pinned object.
    zone.groups
        .push(Group::new(GroupId(1), Qty::from(2), tapped.clone()));
    zone.groups
        .push(Group::new(GroupId(2), Qty::from(3), untapped.clone()));
    zone.insert(untapped.clone(), Qty::ONE, true, GroupId(3));

    // The untap step untaps the first group, so it now equals the second.
    zone.groups[0].state.tapped = false;
    zone.merge_equal_unpinned();

    assert_eq!(zone.groups.len(), 2, "the two equal groups merge");
    assert_eq!(
        zone.groups[0].id,
        GroupId(1),
        "the first group keeps its id"
    );
    assert_eq!(zone.groups[0].qty, Qty::from(5));
    assert!(zone.groups[1].pinned, "a pinned object never merges");
}

use mtg_core::{
    CardDef, CardType, ContinuousEffectRecord, FormatConfig, Game, GroupId, ObjectState, PlayerId,
    Qty, SimpleCatalog, TokenDef, UnorderedZone,
};
use mtg_ir::CardFace;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::filter::Filter;
use std::sync::Arc;
use std::time::{Duration, Instant};

const FAR_BELOW_A_PASS_OVER_TOKENS: Duration = Duration::from_secs(1);

#[test]
fn counted_state_operations_do_not_scale_with_quantity() {
    let mut battlefield = UnorderedZone::new();
    let mut exile = UnorderedZone::new();
    let mut next_id = 1u64;
    let mut gen_id = || {
        let id = GroupId(next_id);
        next_id += 1;
        id
    };

    let token = TokenDef::new(
        "Test Bear Token",
        vec![CardType::Creature],
        Some(2),
        Some(2),
    );
    let state = ObjectState::new_token(token, PlayerId(0));
    let huge_qty = Qty::from(1_000_000_000_000i64); // 10^12

    // 1. Create 10^12 tokens
    let start = Instant::now();
    let gid = battlefield.insert(state, huge_qty, false, gen_id());
    let create_duration = start.elapsed();
    assert!(
        create_duration < FAR_BELOW_A_PASS_OVER_TOKENS,
        "Create took {create_duration:?}"
    );

    // 2. Tap 5
    let start = Instant::now();
    let tapped_id = battlefield
        .modify_state(gid, &Qty::from(5), |s| s.tapped = true, gen_id())
        .expect("tap 5");
    let tap_duration = start.elapsed();
    assert!(
        tap_duration < FAR_BELOW_A_PASS_OVER_TOKENS,
        "Tap took {tap_duration:?}"
    );

    // 3. Untap them
    let start = Instant::now();
    let untapped_id = battlefield
        .modify_state(tapped_id, &Qty::from(5), |s| s.tapped = false, gen_id())
        .expect("untap 5");
    let untap_duration = start.elapsed();
    assert!(
        untap_duration < FAR_BELOW_A_PASS_OVER_TOKENS,
        "Untap took {untap_duration:?}"
    );
    assert_eq!(untapped_id, gid);

    // 4. Move 1,000 to exile
    let start = Instant::now();
    let moved = battlefield
        .split_off(gid, &Qty::from(1_000), gen_id())
        .expect("split 1,000");
    exile.insert(moved.state, moved.qty, false, gen_id());
    let move_duration = start.elapsed();
    assert!(
        move_duration < FAR_BELOW_A_PASS_OVER_TOKENS,
        "Move took {move_duration:?}"
    );

    // 5. Pin one
    let start = Instant::now();
    let pinned_id = battlefield.pin(gid, gen_id()).expect("pin one");
    let pin_duration = start.elapsed();
    assert!(
        pin_duration < FAR_BELOW_A_PASS_OVER_TOKENS,
        "Pin took {pin_duration:?}"
    );
    assert_ne!(pinned_id, gid);

    assert_eq!(
        battlefield.total_count(),
        Qty::from(1_000_000_000_000i64 - 1_000)
    );
    assert_eq!(exile.total_count(), Qty::from(1_000));
}

#[test]
fn test_characteristic_caching_speedup_10000_groups_20_effects() {
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::from_face(
        "test-soldier",
        CardFace {
            name: "Test Soldier".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(1),
            toughness: Some(1),
            ..Default::default()
        },
    ));
    let cat_arc = Arc::new(catalog);
    let config = FormatConfig {
        player_count: 2,
        starting_life: Qty::from(20),
        starting_hand_size: 0,
        ..FormatConfig::default()
    };
    let mut game = Game::new(
        config,
        mtg_core::SeatDeck::from_mains(vec![vec![], vec![]]),
        42,
        cat_arc,
    )
    .expect("game new");

    // Add 20 static effect records
    for i in 0..20 {
        let eff_id = game.gen_effect_id();
        game.add_continuous_effect(ContinuousEffectRecord {
            id: eff_id,
            source: GroupId(999_999),
            controller: 0,
            modification: ContinuousModification::ModifyPt {
                power: 1,
                toughness: 1,
            },
            filter: Some(Filter::HasType(CardType::Creature)),
            condition: None,
            duration: EffectDuration::UntilEndOfTurn,
            timestamp: i + 1,
        });
    }

    // Insert 10,000 distinct groups on the battlefield
    let mut group_ids = Vec::with_capacity(10_000);
    for _ in 0..10_000 {
        let gid = game.gen_group_id();
        let inserted_gid = game.battlefield.insert(
            ObjectState::new_card("test-soldier", PlayerId(0)),
            Qty::ONE,
            true, // pinned: keep distinct groups
            gid,
        );
        group_ids.push(inserted_gid);
    }

    // Ensure cache starts empty
    assert!(game.characteristics_cache.borrow().is_empty());

    // 1. Cold evaluation: query the first group (causes full cache population)
    let first_group = game.battlefield.find(group_ids[0]).unwrap();
    let start_cold = Instant::now();
    let chars_cold = game.compute_characteristics(first_group);
    let cold_duration = start_cold.elapsed();
    // 1 base + 20 effects = 21/21
    assert_eq!(chars_cold.power, Some(21));
    assert_eq!(chars_cold.toughness, Some(21));
    assert_eq!(game.characteristics_cache.borrow().len(), 10_000);

    // 2. Warm evaluations: query 1,000 groups from cache
    let start_warm = Instant::now();
    for &gid in group_ids.iter().take(1_000) {
        let group = game.battlefield.find(gid).unwrap();
        let chars = game.compute_characteristics(group);
        assert_eq!(chars.power, Some(21));
    }
    let warm_1000_duration = start_warm.elapsed();

    println!(
        "Cold full-battlefield computation: {:?}, 1000 warm cached queries: {:?}",
        cold_duration, warm_1000_duration
    );

    // Warm per-lookup time should be vastly faster than cold full-battlefield calculation
    // 1,000 warm cached queries should take less time than the cold full layer run
    // or warm per-query time should be orders of magnitude faster.
    let warm_per_query = warm_1000_duration / 1_000;
    assert!(
        warm_per_query < cold_duration,
        "Warm per-query lookup ({:?}) should be faster than cold calculation ({:?})",
        warm_per_query,
        cold_duration
    );
}

use mtg_core::{
    CardDef, CardType, ContinuousEffectRecord, FormatConfig, Game, GroupId, ObjectState, PlayerId,
    Qty, SimpleCatalog,
};
use mtg_ir::CardFace;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::CounterKind;
use std::sync::Arc;

fn make_game_with_permanents() -> (Game, GroupId, GroupId) {
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::from_face(
        "test-bear",
        CardFace {
            name: "Test Bear".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            ..Default::default()
        },
    ));
    catalog.add(CardDef::from_face(
        "test-wolf",
        CardFace {
            name: "Test Wolf".to_string(),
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

    let gid1 = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-bear", PlayerId(0)),
        Qty::ONE,
        false,
        gid1,
    );
    let gid2 = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-wolf", PlayerId(0)),
        Qty::ONE,
        false,
        gid2,
    );

    (game, gid1, gid2)
}

#[test]
fn test_cache_hit_and_generation_counter() {
    let (game, gid1, gid2) = make_game_with_permanents();

    let g1 = game.battlefield.find(gid1).unwrap();
    let g2 = game.battlefield.find(gid2).unwrap();

    // 1. Initial query populates cache
    let chars1 = game.compute_characteristics(g1);
    assert_eq!(chars1.power, Some(2));
    assert_eq!(game.characteristics_cache.borrow().len(), 2);

    // 2. Second query hits cache
    let chars1_cached = game.compute_characteristics(g1);
    assert_eq!(chars1_cached, chars1);

    let chars2_cached = game.compute_characteristics(g2);
    assert_eq!(chars2_cached.power, Some(1));
}

#[test]
fn test_counter_moves_and_invalidates_cache_on_all_relevant_changes() {
    let (mut game, gid1, _) = make_game_with_permanents();

    let g1 = game.battlefield.find(gid1).unwrap();
    let _ = game.compute_characteristics(g1);
    assert!(!game.characteristics_cache.borrow().is_empty());

    let gen0 = game.characteristics_generation;

    // Change 1: Add +1/+1 counters
    game.modify_battlefield_state(gid1, &Qty::ONE, |state| {
        state.counters.insert(CounterKind::P1P1, Qty::ONE);
    });
    assert!(game.characteristics_generation > gen0);
    assert!(game.characteristics_cache.borrow().is_empty());
    let g1 = game.battlefield.find(gid1).unwrap();
    let chars = game.compute_characteristics(g1);
    assert_eq!(chars.power, Some(3));
    let gen1 = game.characteristics_generation;

    // Change 2: Add continuous effect (e.g. anthem)
    let eff_id = game.gen_effect_id();
    game.add_continuous_effect(ContinuousEffectRecord {
        id: eff_id,
        timestamp: 10,
        source: gid1,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::ModifyPt {
            power: 2,
            toughness: 2,
        },
        filter: Some(Filter::HasType(CardType::Creature)),
        condition: None,
    });
    assert!(game.characteristics_generation > gen1);
    assert!(game.characteristics_cache.borrow().is_empty());
    let g1 = game.battlefield.find(gid1).unwrap();
    let chars = game.compute_characteristics(g1);
    assert_eq!(chars.power, Some(5)); // 2 base + 1 counter + 2 anthem
    let gen2 = game.characteristics_generation;

    // Change 3: Tap permanent
    game.modify_battlefield_state(gid1, &Qty::ONE, |state| {
        state.tapped = true;
    });
    assert!(game.characteristics_generation > gen2);
    assert!(game.characteristics_cache.borrow().is_empty());
    let gen3 = game.characteristics_generation;

    // Change 4: Create tokens on battlefield
    let _ = game.submit(mtg_core::Decision::CreateTokens {
        seat: 0,
        definition: mtg_core::TokenDef::new(
            "Test Bird",
            vec![CardType::Creature],
            Some(1),
            Some(1),
        ),
        qty: Qty::ONE,
    });
    assert!(game.characteristics_generation > gen3);
    assert!(game.characteristics_cache.borrow().is_empty());
    let gen4 = game.characteristics_generation;

    // Change 5: Destroy/remove permanent
    let bird_gid = game
        .battlefield
        .groups
        .iter()
        .find(|g| g.id != gid1 && g.id != GroupId(2))
        .unwrap()
        .id;
    let _ = game.submit(mtg_core::Decision::MoveObjects {
        from_zone: mtg_core::ZoneId::Battlefield,
        to_zone: mtg_core::ZoneId::Graveyard(0),
        group_id: bird_gid,
        qty: Qty::ONE,
    });
    assert!(game.characteristics_generation > gen4);
    assert!(game.characteristics_cache.borrow().is_empty());
}

#[test]
fn test_random_actions_cached_equals_freshly_computed() {
    let (mut game, gid1, gid2) = make_game_with_permanents();

    // Random actions loop: after each action, verify cached characteristics == fresh calculation
    for i in 1..=30 {
        match i % 5 {
            0 => {
                // Add counter
                game.modify_battlefield_state(gid1, &Qty::ONE, |s| {
                    *s.counters.entry(CounterKind::P1P1).or_insert(Qty::ZERO) += &Qty::ONE;
                });
            }
            1 => {
                // Tap/untap
                game.modify_battlefield_state(gid2, &Qty::ONE, |s| {
                    s.tapped = !s.tapped;
                });
            }
            2 => {
                // Add continuous effect
                let eff_id = game.gen_effect_id();
                game.add_continuous_effect(ContinuousEffectRecord {
                    id: eff_id,
                    timestamp: i as u64,
                    source: gid1,
                    controller: 0,
                    duration: EffectDuration::Indefinite,
                    modification: ContinuousModification::ModifyPt {
                        power: 1,
                        toughness: 0,
                    },
                    filter: Some(Filter::SelfRef),
                    condition: None,
                });
            }
            3 => {
                // Change controller
                game.modify_battlefield_state(gid2, &Qty::ONE, |s| {
                    s.controller = PlayerId(1 - s.controller.0);
                });
            }
            _ => {
                // Remove summoning sickness
                game.modify_battlefield_state(gid1, &Qty::ONE, |s| {
                    s.summoning_sick = false;
                });
            }
        }

        // Compare cached with freshly computed
        let fresh_all = mtg_core::layers::compute_battlefield_characteristics(
            &game.battlefield.groups,
            &game.continuous_effects,
            game.catalog.as_ref(),
            &game.life_totals(),
            game.monarch,
        );

        for g in &game.battlefield.groups {
            let cached = game.compute_characteristics(g);
            let fresh = fresh_all.get(&g.id).unwrap();
            assert_eq!(
                cached, *fresh,
                "Mismatch on iteration {i} for group {:?}",
                g.id
            );
        }
    }
}

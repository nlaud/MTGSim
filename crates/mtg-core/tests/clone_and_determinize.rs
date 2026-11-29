use mtg_core::invariants::check_game_invariants;
use mtg_core::{
    CardDef, CardType, ContinuousEffectRecord, FormatConfig, Game, GroupId, ObjectState, PlayerId,
    Qty, SimpleCatalog,
};
use mtg_ir::CardFace;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::filter::Filter;
use std::sync::Arc;
use std::time::Instant;

fn setup_mid_game() -> Game {
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::from_face(
        "forest",
        CardFace {
            name: "Forest".to_string(),
            card_types: vec![CardType::Land],
            ..Default::default()
        },
    ));
    catalog.add(CardDef::from_face(
        "bear",
        CardFace {
            name: "Bear".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            ..Default::default()
        },
    ));
    let cat_arc = Arc::new(catalog);

    let config = FormatConfig {
        player_count: 2,
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        ..Default::default()
    };
    let deck0 = vec!["forest".to_string(); 20];
    let mut deck1 = vec!["bear".to_string(); 20];
    deck1.extend(vec!["forest".to_string(); 20]);
    let mut game = Game::new(
        config,
        mtg_core::SeatDeck::from_mains(vec![deck0, deck1]),
        42,
        cat_arc,
    )
    .expect("game new");

    // Put 6 lands and 4 creatures on battlefield
    for p in 0..2 {
        for _ in 0..6 {
            let gid = game.gen_group_id();
            game.battlefield.insert(
                ObjectState::new_card("forest", PlayerId(p)),
                Qty::ONE,
                false,
                gid,
            );
        }
        for _ in 0..4 {
            let gid = game.gen_group_id();
            game.battlefield.insert(
                ObjectState::new_card("bear", PlayerId(p)),
                Qty::ONE,
                false,
                gid,
            );
        }
    }

    // Add continuous effects
    for i in 0..5 {
        let eff_id = game.gen_effect_id();
        game.add_continuous_effect(ContinuousEffectRecord {
            id: eff_id,
            source: GroupId(1),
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

    // Populate characteristics cache
    for g in &game.battlefield.groups {
        let _ = game.compute_characteristics(g);
    }

    game.turn_number = 5;
    game
}

#[test]
fn test_measure_game_clone_mid_game() {
    let game = setup_mid_game();

    // Warm up
    for _ in 0..100 {
        let _ = game.clone();
    }

    let iterations = 10_000;
    let start = Instant::now();
    for _ in 0..iterations {
        let _ = std::hint::black_box(game.clone());
    }
    let elapsed = start.elapsed();
    let per_clone_us = elapsed.as_micros() as f64 / iterations as f64;
    let per_clone_ns = elapsed.as_nanos() as f64 / iterations as f64;

    println!(
        "Game::clone on mid-game: {iterations} iterations in {:?} ({per_clone_us:.3} us/clone, {per_clone_ns:.1} ns/clone)",
        elapsed
    );
}

#[test]
fn test_determinize_invariants_and_seat_view() {
    let game = setup_mid_game();
    let mut rng = mtg_core::rng::Rng::seed_from_u64(12345);

    for seat in 0..2 {
        let det = game.determinize(seat, &mut rng);

        // Invariants pass
        assert!(check_game_invariants(&det).is_ok());

        // Seat view of `seat` is identical before and after
        assert_eq!(game.seat_view(seat), det.seat_view(seat));
    }
}

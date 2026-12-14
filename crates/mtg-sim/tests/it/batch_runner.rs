use crate::common;

use common::{setup_test_environment, write_green_and_red_decks};

use mtg_core::FormatConfig;
use mtg_sim::bot::RandomBot;
use mtg_sim::decks::{build_catalog_for_decks, load_deck};
use mtg_sim::runner::{
    BatchSpec, Entrant, EntrantSchedule, GameCaps, build_entrant_schedule, run_batch,
};
use std::sync::Arc;

#[tokio::test(flavor = "multi_thread")]
async fn test_identical_game_records_for_1_and_8_threads() {
    let ctx = setup_test_environment().await;
    write_green_and_red_decks(&ctx);

    let green = load_deck("synthetic-green", &ctx.data_dir, &ctx.db).expect("green");
    let red = load_deck("synthetic-red", &ctx.data_dir, &ctx.db).expect("red");
    let catalog = build_catalog_for_decks(&ctx.db, &[green.clone(), red.clone()]).expect("catalog");

    let config = FormatConfig {
        starting_life: mtg_core::qty::Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count: 2,
        ..Default::default()
    };

    let spec_base = BatchSpec {
        games: 24,
        run_seed: 54321,
        threads: Some(1),
        config,
        caps: GameCaps {
            max_turns: 40,
            max_decisions: 1000,
            ..GameCaps::default()
        },
        catalog,
        deck_table: vec![green.cards, red.cards],
        commander_table: Vec::new(),
        companion_table: Vec::new(),
        entrants: EntrantSchedule::Pool(vec![
            Entrant::new(
                0,
                Arc::new(|| Ok(Box::new(RandomBot::new()))),
                "random_green_0",
            ),
            Entrant::new(
                1,
                Arc::new(|| Ok(Box::new(RandomBot::new()))),
                "random_red_0",
            ),
            Entrant::new(
                0,
                Arc::new(|| Ok(Box::new(RandomBot::new()))),
                "random_green_1",
            ),
            Entrant::new(
                1,
                Arc::new(|| Ok(Box::new(RandomBot::new()))),
                "random_red_1",
            ),
        ]),
    };

    let mut records_1 = Vec::new();
    let spec_1 = BatchSpec {
        threads: Some(1),
        ..spec_base.clone()
    };
    run_batch(spec_1, |r| records_1.push(r));
    records_1.sort_by_key(|r| r.game);

    let mut records_8 = Vec::new();
    let spec_8 = BatchSpec {
        threads: Some(8),
        ..spec_base
    };
    run_batch(spec_8, |r| records_8.push(r));
    records_8.sort_by_key(|r| r.game);

    assert_eq!(records_1.len(), 24);
    assert_eq!(records_8.len(), 24);

    for (r1, r8) in records_1.iter().zip(records_8.iter()) {
        assert_eq!(r1.game, r8.game);
        assert_eq!(r1.seed, r8.seed);
        assert_eq!(r1.turns, r8.turns);
        assert_eq!(r1.decisions, r8.decisions);
        assert_eq!(r1.capped, r8.capped);
        assert_eq!(r1.engine_error, r8.engine_error);
        assert_eq!(r1.starting_player, r8.starting_player);
        assert_eq!(r1.seats, r8.seats);
        assert_eq!(r1.decision_list, r8.decision_list);
    }
}

#[test]
fn test_schedule_4_entrants_2_seats_all_6_pairs() {
    let pool = vec![
        Entrant::new(0, Arc::new(|| Ok(Box::new(RandomBot::new()))), "e0"),
        Entrant::new(1, Arc::new(|| Ok(Box::new(RandomBot::new()))), "e1"),
        Entrant::new(0, Arc::new(|| Ok(Box::new(RandomBot::new()))), "e2"),
        Entrant::new(1, Arc::new(|| Ok(Box::new(RandomBot::new()))), "e3"),
    ];
    let schedule = build_entrant_schedule(&EntrantSchedule::Pool(pool), 2);
    assert_eq!(schedule.len(), 12);

    let mut pair_counts: std::collections::HashMap<(String, String), usize> =
        std::collections::HashMap::new();
    for pod in &schedule {
        assert_eq!(pod.len(), 2);
        let mut labels = [pod[0].label.clone(), pod[1].label.clone()];
        labels.sort();
        *pair_counts
            .entry((labels[0].clone(), labels[1].clone()))
            .or_insert(0) += 1;
    }

    assert_eq!(pair_counts.len(), 6, "All 6 pairs must be present");
    for (pair, count) in &pair_counts {
        assert_eq!(*count, 2, "Pair {:?} must meet exactly 2 times", pair);
    }
}

#[test]
fn test_schedule_5_entrants_3_seats_all_10_pods() {
    let pool: Vec<Entrant> = (0..5)
        .map(|i| {
            Entrant::new(
                i % 2,
                Arc::new(|| Ok(Box::new(RandomBot::new()))),
                format!("e{i}"),
            )
        })
        .collect();
    let schedule = build_entrant_schedule(&EntrantSchedule::Pool(pool), 3);
    assert_eq!(schedule.len(), 30);

    let mut pod_counts: std::collections::HashMap<Vec<String>, usize> =
        std::collections::HashMap::new();
    for pod in &schedule {
        assert_eq!(pod.len(), 3);
        let mut labels: Vec<String> = pod.iter().map(|e| e.label.clone()).collect();
        labels.sort();
        *pod_counts.entry(labels).or_insert(0) += 1;
    }

    assert_eq!(pod_counts.len(), 10, "All 10 pods must be present");
    for (pod, count) in &pod_counts {
        assert_eq!(
            *count, 3,
            "Pod {:?} must appear exactly 3 times (once per rotation)",
            pod
        );
    }
}

#[test]
fn test_schedule_seat_counts_balance() {
    let pool4: Vec<Entrant> = (0..4)
        .map(|i| {
            Entrant::new(
                i % 2,
                Arc::new(|| Ok(Box::new(RandomBot::new()))),
                format!("e{i}"),
            )
        })
        .collect();
    let schedule4 = build_entrant_schedule(&EntrantSchedule::Pool(pool4), 2);
    let mut seat_counts4 = std::collections::HashMap::new();
    for pod in &schedule4 {
        for (seat, entrant) in pod.iter().enumerate() {
            *seat_counts4
                .entry((entrant.label.clone(), seat))
                .or_insert(0) += 1;
        }
    }
    for e in 0..4 {
        for s in 0..2 {
            let count = seat_counts4
                .get(&(format!("e{e}"), s))
                .copied()
                .unwrap_or(0);
            assert_eq!(
                count, 3,
                "Entrant e{e} in seat {s} must appear exactly 3 times"
            );
        }
    }

    let pool5: Vec<Entrant> = (0..5)
        .map(|i| {
            Entrant::new(
                i % 2,
                Arc::new(|| Ok(Box::new(RandomBot::new()))),
                format!("e{i}"),
            )
        })
        .collect();
    let schedule5 = build_entrant_schedule(&EntrantSchedule::Pool(pool5), 3);
    let mut seat_counts5 = std::collections::HashMap::new();
    for pod in &schedule5 {
        for (seat, entrant) in pod.iter().enumerate() {
            *seat_counts5
                .entry((entrant.label.clone(), seat))
                .or_insert(0) += 1;
        }
    }
    for e in 0..5 {
        for s in 0..3 {
            let count = seat_counts5
                .get(&(format!("e{e}"), s))
                .copied()
                .unwrap_or(0);
            assert_eq!(
                count, 6,
                "Entrant e{e} in seat {s} must appear exactly 6 times"
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_random_games_across_2_3_4_seats_with_no_engine_errors() {
    let ctx = setup_test_environment().await;
    write_green_and_red_decks(&ctx);

    let green = load_deck("synthetic-green", &ctx.data_dir, &ctx.db).expect("green");
    let red = load_deck("synthetic-red", &ctx.data_dir, &ctx.db).expect("red");
    let catalog = build_catalog_for_decks(&ctx.db, &[green.clone(), red.clone()]).expect("catalog");

    let num_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let seat_counts = [(2, 100), (3, 100), (4, 100)];

    let mut total_run = 0;

    for (seats, games) in seat_counts {
        let config = FormatConfig {
            starting_life: mtg_core::qty::Qty::from(20),
            starting_hand_size: 7,
            max_hand_size: 7,
            player_count: seats,
            ..Default::default()
        };

        let pool: Vec<Entrant> = (0..=seats)
            .map(|i| {
                Entrant::new(
                    i % 2,
                    Arc::new(|| Ok(Box::new(RandomBot::new()))),
                    format!("bot_{i}"),
                )
            })
            .collect();

        let spec = BatchSpec {
            games,
            run_seed: 98765 + seats as u64 * 1000,
            threads: Some(num_threads),
            config,
            caps: GameCaps {
                max_turns: 50,
                max_decisions: 1500,
                ..GameCaps::default()
            },
            catalog: catalog.clone(),
            deck_table: vec![green.cards.clone(), red.cards.clone()],
            commander_table: Vec::new(),
            companion_table: Vec::new(),
            entrants: EntrantSchedule::Pool(pool),
        };

        let mut errors = Vec::new();
        let mut count = 0;

        run_batch(spec, |r| {
            count += 1;
            if let Some(err) = r.engine_error {
                errors.push((r.game, err));
            }
        });

        assert_eq!(count, games, "Expected {games} games for {seats} seats");
        assert!(
            errors.is_empty(),
            "Found {} engine errors in {seats}-seat games: {:?}",
            errors.len(),
            errors
        );

        total_run += count;
    }

    assert_eq!(total_run, 300, "Must have run 300 total games");
    println!("Successfully ran 300 random games across 2, 3, and 4 seats with 0 engine errors!");
}

#[ignore = "Slow; run in release with --ignored"]
#[tokio::test(flavor = "multi_thread")]
async fn test_2000_random_games_across_2_3_4_seats_with_no_engine_errors() {
    let ctx = setup_test_environment().await;
    write_green_and_red_decks(&ctx);

    let green = load_deck("synthetic-green", &ctx.data_dir, &ctx.db).expect("green");
    let red = load_deck("synthetic-red", &ctx.data_dir, &ctx.db).expect("red");
    let catalog = build_catalog_for_decks(&ctx.db, &[green.clone(), red.clone()]).expect("catalog");

    let num_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let seat_counts = [(2, 700), (3, 650), (4, 650)];

    let mut total_run = 0;

    for (seats, games) in seat_counts {
        let config = FormatConfig {
            starting_life: mtg_core::qty::Qty::from(20),
            starting_hand_size: 7,
            max_hand_size: 7,
            player_count: seats,
            ..Default::default()
        };

        let pool: Vec<Entrant> = (0..=seats)
            .map(|i| {
                Entrant::new(
                    i % 2,
                    Arc::new(|| Ok(Box::new(RandomBot::new()))),
                    format!("bot_{i}"),
                )
            })
            .collect();

        let spec = BatchSpec {
            games,
            run_seed: 98765 + seats as u64 * 1000,
            threads: Some(num_threads),
            config,
            caps: GameCaps {
                max_turns: 50,
                max_decisions: 1500,
                ..GameCaps::default()
            },
            catalog: catalog.clone(),
            deck_table: vec![green.cards.clone(), red.cards.clone()],
            commander_table: Vec::new(),
            companion_table: Vec::new(),
            entrants: EntrantSchedule::Pool(pool),
        };

        let mut errors = Vec::new();
        let mut count = 0;

        run_batch(spec, |r| {
            count += 1;
            if let Some(err) = r.engine_error {
                errors.push((r.game, err));
            }
        });

        assert_eq!(count, games, "Expected {games} games for {seats} seats");
        assert!(
            errors.is_empty(),
            "Found {} engine errors in {seats}-seat games: {:?}",
            errors.len(),
            errors
        );

        total_run += count;
    }

    assert_eq!(total_run, 2000, "Must have run 2,000 total games");
    println!("Successfully ran 2,000 random games across 2, 3, and 4 seats with 0 engine errors!");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_that_cannot_start_records_an_error_for_its_game() {
    let ctx = setup_test_environment().await;
    write_green_and_red_decks(&ctx);
    let green = load_deck("synthetic-green", &ctx.data_dir, &ctx.db).expect("green");
    let catalog = build_catalog_for_decks(&ctx.db, std::slice::from_ref(&green)).expect("catalog");

    let spec = BatchSpec {
        games: 2,
        run_seed: 7,
        threads: Some(1),
        config: FormatConfig::default(),
        caps: GameCaps::default(),
        catalog,
        deck_table: vec![green.cards],
        commander_table: Vec::new(),
        companion_table: Vec::new(),
        entrants: EntrantSchedule::Fixed(vec![
            Entrant::new(0, Arc::new(|| Ok(Box::new(RandomBot::new()))), "random"),
            Entrant::new(
                0,
                Arc::new(|| Err(std::io::Error::other("no such program"))),
                "missing",
            ),
        ]),
    };

    let mut records = Vec::new();
    run_batch(spec, |r| records.push(r));

    assert_eq!(records.len(), 2);
    for record in records {
        assert_eq!(
            record.engine_error.as_deref(),
            Some("cannot start bot 'missing': no such program")
        );
        assert!(record.decision_list.is_empty());
        let bots: Vec<&str> = record.seats.iter().map(|s| s.bot.as_str()).collect();
        assert_eq!(bots, ["random", "missing"]);
    }
}

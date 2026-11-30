use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, PriorityAction, Qty, Rng,
    SimpleCatalog, generate_legal_decision, replay,
};
use mtg_replay::{PackHeader, PackReader, PackWriter, ReplayMeta, decode_replay, encode_replay};
use std::sync::Arc;
use tempfile::tempdir;

fn make_synthetic_catalog() -> Arc<SimpleCatalog> {
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::new(
        "test-forest",
        "Test Forest",
        vec![CardType::Land],
    ));
    catalog.add(CardDef::new(
        "test-bear",
        "Test Bear",
        vec![CardType::Creature],
    ));
    Arc::new(catalog)
}

fn make_test_deck() -> Vec<String> {
    let mut deck = Vec::new();
    for _ in 0..20 {
        deck.push("test-forest".to_string());
    }
    for _ in 0..20 {
        deck.push("test-bear".to_string());
    }
    deck
}

fn run_game(
    player_count: usize,
    max_turns: u32,
    seed: u64,
    catalog: Arc<SimpleCatalog>,
) -> (Game, mtg_core::ReplayFile) {
    let config = FormatConfig {
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count,
        ..Default::default()
    };
    let decks = vec![make_test_deck(); player_count];
    let mut game = Game::new(config, mtg_core::SeatDeck::from_mains(decks), seed, catalog)
        .expect("create game");
    let mut rng = Rng::seed_from_u64(seed);

    while game.turn_number <= max_turns {
        let req = game.advance();
        if matches!(req, DecisionRequest::GameOver(_)) {
            break;
        }
        let decision = generate_legal_decision(&game, &mut rng).expect("generate legal decision");
        game.submit(decision).expect("submit decision");
    }
    let replay_file = game.to_replay_file();
    (game, replay_file)
}

fn greedy_decision(game: &Game, rng: &mut Rng) -> Option<Decision> {
    let req = game.pending_request.as_ref()?;
    match req {
        DecisionRequest::Mulligan { .. } => Some(Decision::Keep),
        DecisionRequest::LondonMulliganBottom { cards, count, .. } => {
            let card_ids = cards.iter().take(*count).copied().collect();
            Some(Decision::LondonMulliganBottom { card_ids })
        }
        DecisionRequest::Priority { actions, .. } => {
            // Greedy: play land, cast creature, else pass
            for a in actions {
                if let PriorityAction::PlayLand { group_id } = a {
                    return Some(Decision::PlayLand {
                        group_id: *group_id,
                    });
                }
            }
            for a in actions {
                if let PriorityAction::CastSpell { group_id } = a {
                    return Some(Decision::CastSpell {
                        group_id: *group_id,
                    });
                }
            }
            Some(Decision::PassPriority)
        }
        DecisionRequest::DeclareAttackers {
            legal_attackers,
            defenders,
            ..
        } => {
            let mut attacks = Vec::new();
            if !defenders.is_empty() {
                for &att in legal_attackers {
                    attacks.push((att, Qty::ONE, defenders[0]));
                }
            }
            Some(Decision::DeclareAttackers { attacks })
        }
        DecisionRequest::DeclareBlockers { .. } => {
            Some(Decision::DeclareBlockers { blocks: Vec::new() })
        }
        _ => generate_legal_decision(game, rng),
    }
}

fn run_greedy_game(
    max_turns: u32,
    seed: u64,
    catalog: Arc<SimpleCatalog>,
) -> (Game, mtg_core::ReplayFile) {
    let config = FormatConfig {
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count: 2,
        ..Default::default()
    };
    let decks = vec![make_test_deck(); 2];
    let mut game = Game::new(config, mtg_core::SeatDeck::from_mains(decks), seed, catalog)
        .expect("create game");
    let mut rng = Rng::seed_from_u64(seed);

    while game.turn_number <= max_turns {
        let req = game.advance();
        if matches!(req, DecisionRequest::GameOver(_)) {
            break;
        }
        let decision = greedy_decision(&game, &mut rng).expect("greedy decision");
        game.submit(decision).expect("submit decision");
    }
    let replay_file = game.to_replay_file();
    (game, replay_file)
}

#[test]
fn test_mtgr_round_trip_2_3_4_seats() {
    let catalog = make_synthetic_catalog();

    for player_count in [2, 3, 4] {
        let (original_game, original_file) =
            run_game(player_count, 12, 100 + player_count as u64, catalog.clone());

        let encoded_bytes = encode_replay(&original_file);
        assert!(
            encoded_bytes.starts_with(b"MTGR"),
            "Header must begin with MTGR"
        );
        assert_eq!(encoded_bytes[4], 1, "Format version byte must be 1");

        let decoded_file = decode_replay(&encoded_bytes).expect("decode .mtgr");
        assert_eq!(
            original_file, decoded_file,
            "Decoded ReplayFile must be identical to original for {player_count} seats"
        );

        let replayed_game = replay(&decoded_file, catalog.clone(), None).expect("replay decoded");
        assert_eq!(
            original_game.full_view(),
            replayed_game.full_view(),
            "Full view after replaying must match original for {player_count} seats"
        );
    }
}

#[test]
fn test_pack_round_trip_2_3_4_seats() {
    let catalog = make_synthetic_catalog();
    let dir = tempdir().expect("tempdir");
    let pack_path = dir.path().join("games.mtgpack");

    let header = PackHeader::new(
        mtg_core::ENGINE_VERSION.to_string(),
        FormatConfig::default(),
        vec![make_test_deck()],
        vec!["bot1".to_string(), "bot2".to_string()],
    );

    let mut writer = PackWriter::create(&pack_path, header.clone()).expect("create writer");
    let mut games = Vec::new();

    for (i, player_count) in [2, 3, 4].into_iter().enumerate() {
        let (game, file) = run_game(player_count, 10, 200 + i as u64, catalog.clone());
        let meta = ReplayMeta {
            game: i as u64,
            seed: file.seed,
            decks: vec![0; player_count],
            bots: (0..player_count).map(|s| format!("bot-{}", s)).collect(),
            placements: (1..=player_count as u8).collect(),
            starting_player: 0,
            turns: game.turn_number,
            decisions: file.decisions.len() as u32,
            mulligans: vec![0; player_count],
            capped: false,
            engine_error: false,
        };
        writer
            .write_game(&meta, &file.decisions)
            .expect("write game");
        games.push((game, file, meta));
    }

    writer.finish().expect("finish writer");

    let reader = PackReader::open(&pack_path).expect("open reader");
    assert_eq!(reader.record_count(), 3);
    assert!(!reader.is_truncated());

    let index = reader.index();
    assert_eq!(index.len(), 3);

    for (game, original_file, meta) in &games {
        assert_eq!(&index[meta.game as usize], meta);
        let decoded_file = reader.game(meta.game).expect("get game from pack");

        assert_eq!(
            &decoded_file.decisions, &original_file.decisions,
            "Decisions must match exactly"
        );
        assert_eq!(decoded_file.seed, original_file.seed);

        let replayed = replay(&decoded_file, catalog.clone(), None).expect("replay pack game");
        assert_eq!(
            game.full_view(),
            replayed.full_view(),
            "Full view after replay must match original"
        );
    }
}

#[test]
fn test_index_lists_all_games_without_decoding_records() {
    let dir = tempdir().expect("tempdir");
    let pack_path = dir.path().join("unordered.mtgpack");

    let header = PackHeader::new(
        mtg_core::ENGINE_VERSION.to_string(),
        FormatConfig::default(),
        vec![make_test_deck()],
        vec!["bot_a".to_string(), "bot_b".to_string()],
    );

    let mut writer = PackWriter::create(&pack_path, header).expect("create writer");

    // Write games in arbitrary order: 42, 7, 99
    let arbitrary_order = [42u64, 7, 99];
    for &game_id in &arbitrary_order {
        let meta = ReplayMeta {
            game: game_id,
            seed: game_id * 100,
            decks: vec![0, 0],
            bots: vec!["bot_a".into(), "bot_b".into()],
            placements: vec![1, 2],
            starting_player: 0,
            turns: 5,
            decisions: 2,
            mulligans: vec![0, 0],
            capped: false,
            engine_error: false,
        };
        let decisions = vec![Decision::PassPriority, Decision::PassPriority];
        writer.write_game(&meta, &decisions).expect("write game");
    }

    writer.finish().expect("finish writer");

    let reader = PackReader::open(&pack_path).expect("open reader");
    let index = reader.index();

    assert_eq!(index.len(), 3);
    assert_eq!(index[0].game, 42);
    assert_eq!(index[1].game, 7);
    assert_eq!(index[2].game, 99);

    // Lookup by game id
    let g7 = reader.game(7).expect("find game 7");
    assert_eq!(g7.seed, 700);

    let g42 = reader.game(42).expect("find game 42");
    assert_eq!(g42.seed, 4200);

    let g99 = reader.game(99).expect("find game 99");
    assert_eq!(g99.seed, 9900);
}

#[test]
fn test_size_budget_200_games() {
    let catalog = make_synthetic_catalog();
    let dir = tempdir().expect("tempdir");
    let pack_path = dir.path().join("budget.mtgpack");

    let header = PackHeader::new(
        mtg_core::ENGINE_VERSION.to_string(),
        FormatConfig::default(),
        vec![make_test_deck()],
        vec!["greedy1".into(), "greedy2".into()],
    );

    let mut writer = PackWriter::create(&pack_path, header).expect("create writer");
    let num_games = 200;

    for i in 0..num_games {
        let (game, file) = run_greedy_game(15, 1000 + i as u64, catalog.clone());
        let meta = ReplayMeta {
            game: i as u64,
            seed: file.seed,
            decks: vec![0, 0],
            bots: vec!["greedy1".into(), "greedy2".into()],
            placements: vec![1, 2],
            starting_player: 0,
            turns: game.turn_number,
            decisions: file.decisions.len() as u32,
            mulligans: vec![0, 0],
            capped: false,
            engine_error: false,
        };
        writer
            .write_game(&meta, &file.decisions)
            .expect("write game");
    }

    writer.finish().expect("finish writer");

    let metadata = std::fs::metadata(&pack_path).expect("pack file metadata");
    let total_file_size = metadata.len();
    let mean_record_size = total_file_size as f64 / num_games as f64;

    println!(
        "Total pack file size for {} games: {} bytes (mean: {:.2} bytes/record)",
        num_games, total_file_size, mean_record_size
    );

    // Budget requirement: mean pack record at most 2 KB (2048 bytes)
    assert!(
        mean_record_size <= 2048.0,
        "Mean pack record size must be at most 2 KB (2048 bytes), was {:.2} bytes",
        mean_record_size
    );
}

#[test]
fn test_truncated_pack_read_up_to_last_whole_record() {
    let dir = tempdir().expect("tempdir");
    let pack_path = dir.path().join("truncated.mtgpack");

    let header = PackHeader::new(
        mtg_core::ENGINE_VERSION.to_string(),
        FormatConfig::default(),
        vec![make_test_deck()],
        vec!["bot1".into(), "bot2".into()],
    );

    // 1. Pack where finish() was not called (crash cut short before index footer)
    {
        let mut writer = PackWriter::create(&pack_path, header.clone()).expect("create writer");
        for i in 0..5 {
            let meta = ReplayMeta {
                game: i,
                seed: i * 50,
                decks: vec![0, 0],
                bots: vec!["bot1".into(), "bot2".into()],
                placements: vec![1, 2],
                starting_player: 0,
                turns: 4,
                decisions: 3,
                mulligans: vec![0, 0],
                capped: false,
                engine_error: false,
            };
            let decisions = vec![
                Decision::PassPriority,
                Decision::PassPriority,
                Decision::PassPriority,
            ];
            writer.write_game(&meta, &decisions).expect("write game");
        }
        // Explicitly drop writer without calling finish()
        drop(writer);
    }

    let reader = PackReader::open(&pack_path).expect("open reader on unfinished pack");
    assert!(
        reader.is_truncated(),
        "Reader must report truncation when footer is missing"
    );
    assert_eq!(
        reader.record_count(),
        5,
        "Reader must recover all 5 whole records"
    );

    for i in 0..5 {
        let game = reader.game(i).expect("retrieve game from recovered pack");
        assert_eq!(game.decisions.len(), 3);
        assert_eq!(game.seed, i * 50);
    }

    // 2. Pack truncated mid-record
    let bytes = std::fs::read(&pack_path).expect("read file bytes");
    // Cut 20 bytes off the end of the last record
    let truncated_bytes = &bytes[..bytes.len() - 20];

    let partial_reader = PackReader::from_bytes(truncated_bytes).expect("open from partial bytes");
    assert!(partial_reader.is_truncated());
    assert_eq!(
        partial_reader.record_count(),
        4,
        "Partial reader must recover exactly the first 4 whole records, dropping the incomplete 5th"
    );

    for i in 0..4 {
        let game = partial_reader.game(i).expect("retrieve whole game");
        assert_eq!(game.seed, i * 50);
    }
}

#[test]
fn test_pack_handles_100k_games_metadata() {
    let dir = tempdir().expect("tempdir");
    let pack_path = dir.path().join("100k.mtgpack");

    let header = PackHeader::new(
        mtg_core::ENGINE_VERSION.to_string(),
        FormatConfig::default(),
        vec![make_test_deck()],
        vec!["fast_bot_1".into(), "fast_bot_2".into()],
    );

    let mut writer = PackWriter::create(&pack_path, header).expect("create writer");
    let num_games = 100_000u64;

    let sample_decisions = vec![Decision::PassPriority, Decision::PassPriority];

    // Write in pseudo-random / permuted order to verify handling arbitrary game order
    for i in 0..num_games {
        // Linear congruential generator step for permutation
        let game_id = (i.wrapping_mul(48271)) % num_games;
        let meta = ReplayMeta {
            game: game_id,
            seed: game_id,
            decks: vec![0, 0],
            bots: vec!["fast_bot_1".into(), "fast_bot_2".into()],
            placements: vec![1, 2],
            starting_player: 0,
            turns: 3,
            decisions: 2,
            mulligans: vec![0, 0],
            capped: false,
            engine_error: false,
        };
        writer
            .write_game(&meta, &sample_decisions)
            .expect("write game");
    }

    writer.finish().expect("finish writer");

    let reader = PackReader::open(&pack_path).expect("open reader on 100k pack");
    assert_eq!(reader.record_count(), 100_000);
    assert!(!reader.is_truncated());

    // Verify O(1) lookups for arbitrary game IDs
    for test_id in [0, 1, 42, 1337, 50_000, 99_999] {
        let game = reader.game(test_id).expect("retrieve game by id");
        assert_eq!(game.seed, test_id);
        assert_eq!(game.decisions.len(), 2);
    }
}

#[test]
fn test_deck_names_are_kept_and_old_headers_have_none() {
    let dir = tempdir().expect("tempdir");
    let header = PackHeader::new(
        mtg_core::ENGINE_VERSION.to_string(),
        FormatConfig::default(),
        vec![make_test_deck(), make_test_deck()],
        vec!["bot".to_string()],
    )
    .with_deck_names(vec!["red".to_string(), "green".to_string()]);
    let named = dir.path().join("named.mtgpack");
    PackWriter::create(&named, header)
        .expect("create writer")
        .finish()
        .expect("finish writer");
    let reader = PackReader::open(&named).expect("open named pack");
    assert_eq!(reader.header().deck_names, vec!["red", "green"]);

    // A header written before deck names existed has no such field.
    let mut json = serde_json::to_value(reader.header()).expect("header json");
    json.as_object_mut().expect("object").remove("deckNames");
    let old: PackHeader = serde_json::from_value(json).expect("old header reads");
    assert!(old.deck_names.is_empty());
}

#[test]
fn test_pack_carries_commanders_and_companions_per_deck() {
    let dir = tempdir().expect("tempdir");
    let pack_path = dir.path().join("commanders.mtgpack");
    let header = PackHeader::new(
        mtg_core::ENGINE_VERSION.to_string(),
        FormatConfig::default(),
        vec![make_test_deck(), make_test_deck()],
        vec!["bot_a".to_string(), "bot_b".to_string()],
    )
    .with_commanders(
        vec![vec!["commander-a".to_string()], Vec::new()],
        vec![None, Some("companion-b".to_string())],
    );
    let mut writer = PackWriter::create(&pack_path, header).expect("create writer");
    let meta = ReplayMeta {
        game: 0,
        seed: 5,
        decks: vec![0, 1],
        bots: vec!["bot_a".into(), "bot_b".into()],
        placements: vec![1, 2],
        starting_player: 0,
        turns: 1,
        decisions: 0,
        mulligans: vec![0, 0],
        capped: false,
        engine_error: false,
    };
    writer.write_game(&meta, &[]).expect("write game");
    writer.finish().expect("finish");

    let reader = PackReader::open(&pack_path).expect("open reader");
    let file = reader.game(0).expect("game");
    assert_eq!(
        file.commanders,
        vec![vec!["commander-a".to_string()], Vec::<String>::new()]
    );
    assert_eq!(file.companions, vec![None, Some("companion-b".to_string())]);
}

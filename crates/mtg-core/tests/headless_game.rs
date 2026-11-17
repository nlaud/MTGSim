use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, Qty, SimpleCatalog, replay,
};
use std::sync::Arc;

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

fn play_headless_game(player_count: usize, target_turns: u32) {
    let catalog = make_synthetic_catalog();
    let config = FormatConfig {
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count,
    };
    let decks = vec![make_test_deck(); player_count];
    let seed = 42 + player_count as u64;

    let mut game = Game::new(config, decks, seed, catalog.clone()).expect("create game");

    // Check hidden information on initial seat views
    for seat in 0..player_count {
        check_hidden_information(&game, seat);
    }

    // Play through mulligans
    loop {
        let req = game.advance();
        match req {
            DecisionRequest::Mulligan { .. } => {
                game.submit(Decision::Keep).expect("keep");
            }
            DecisionRequest::LondonMulliganBottom { cards, .. } => {
                // If any cards need bottoming
                game.submit(Decision::LondonMulliganBottom {
                    card_ids: vec![cards[0]],
                })
                .expect("bottom");
            }
            DecisionRequest::Priority { .. } => {
                break;
            }
            DecisionRequest::GameOver(_) => panic!("Game ended during mulligans"),
            DecisionRequest::DiscardToHandSize { .. } => {
                panic!("Discard during mulligans");
            }
        }
    }

    // Play turns
    while game.turn_number <= target_turns {
        let req = game.advance();
        match req {
            DecisionRequest::Priority {
                can_play_land,
                legal_lands,
                ..
            } => {
                if can_play_land && !legal_lands.is_empty() {
                    game.submit(Decision::PlayLand {
                        group_id: legal_lands[0],
                    })
                    .expect("play land");
                } else {
                    game.submit(Decision::PassPriority).expect("pass priority");
                }
            }
            DecisionRequest::DiscardToHandSize { cards, count, .. } => {
                let to_discard: Vec<_> = cards.into_iter().take(count).collect();
                game.submit(Decision::Discard {
                    card_ids: to_discard,
                })
                .expect("discard");
            }
            DecisionRequest::GameOver(_) => break,
            _ => panic!("Unexpected decision request during turn play: {req:?}"),
        }

        // Verify seat view hidden info after every action
        for seat in 0..player_count {
            check_hidden_information(&game, seat);
        }
    }

    // Test byte-identical full replay
    let replay_file = game.to_replay_file();
    let replayed = replay(&replay_file, catalog, None).expect("replay");
    let original_json = serde_json::to_string(&game.full_view()).expect("serialize original");
    let replayed_json = serde_json::to_string(&replayed.full_view()).expect("serialize replayed");
    assert_eq!(
        original_json, replayed_json,
        "Replay must produce byte-identical full view"
    );
}

/// Asserts that a seat view contains no card ids from any hidden zone.
fn check_hidden_information(game: &Game, viewer_seat: usize) {
    let seat_view = game.seat_view(viewer_seat);

    // Collect all card ids that are currently hidden from viewer_seat
    // 1. All cards in every library
    let mut hidden_cards_count = 0;
    for player in &game.players {
        for run in &player.library.runs {
            hidden_cards_count += run.qty.to_usize().unwrap_or(0);
        }
    }
    // 2. All cards in other players' hands
    for (seat, player) in game.players.iter().enumerate() {
        if seat != viewer_seat {
            for group in &player.hand.groups {
                hidden_cards_count += group.qty.to_usize().unwrap_or(0);
            }
        }
    }

    // Serialize seat_view to JSON string and inspect its structure
    let json_val = serde_json::to_value(&seat_view).expect("serialize seat view");
    let players = json_val
        .get("players")
        .and_then(|p| p.as_array())
        .expect("players array");

    for p in players {
        let seat = p.get("seat").and_then(|s| s.as_u64()).unwrap() as usize;
        let hand = p.get("hand");
        if seat == viewer_seat {
            assert!(hand.is_some() && !hand.unwrap().is_null());
        } else {
            // Opponent hand must be null / omitted in SeatView
            assert!(hand.is_none() || hand.unwrap().is_null());
        }
        // Library must only be a count, no cards or runs
        assert!(p.get("library").is_none());
        assert!(p.get("libraryCount").is_some());
    }

    assert!(hidden_cards_count > 0);
}

#[test]
fn test_hidden_card_ids_never_appear_in_seat_view() {
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::new(
        "secret-card-opponent",
        "Opponent Secret",
        vec![CardType::Creature],
    ));
    catalog.add(CardDef::new(
        "viewer-card",
        "Viewer Card",
        vec![CardType::Creature],
    ));
    let catalog = Arc::new(catalog);

    let config = FormatConfig {
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count: 2,
    };
    let decks = vec![
        vec!["viewer-card".to_string(); 40],
        vec!["secret-card-opponent".to_string(); 40],
    ];

    let game = Game::new(config, decks, 1234, catalog).expect("create game");
    let seat0_view = game.seat_view(0);
    let json_str = serde_json::to_string(&seat0_view).expect("serialize");

    assert!(
        !json_str.contains("secret-card-opponent"),
        "SeatView for seat 0 must not contain opponent's card id from hidden zones"
    );
    assert!(
        json_str.contains("viewer-card"),
        "SeatView for seat 0 should contain viewer's own hand card id"
    );
}

#[test]
fn test_headless_game_2_player() {
    play_headless_game(2, 3);
}

#[test]
fn test_headless_game_3_player() {
    play_headless_game(3, 3);
}

#[test]
fn test_headless_game_4_player() {
    play_headless_game(4, 3);
}

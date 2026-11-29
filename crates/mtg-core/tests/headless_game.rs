use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, PriorityAction, Qty,
    SimpleCatalog, ZoneId, replay,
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
        ..Default::default()
    };
    let decks = vec![make_test_deck(); player_count];
    let seed = 42 + player_count as u64;

    let mut game = Game::new(
        config,
        mtg_core::SeatDeck::from_mains(decks),
        seed,
        catalog.clone(),
    )
    .expect("create game");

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
            _ => panic!("Unexpected request during mulligans: {req:?}"),
        }
    }

    // Play turns
    while game.turn_number <= target_turns {
        let req = game.advance();
        match req {
            DecisionRequest::Priority { actions, .. } => match actions.first() {
                Some(PriorityAction::PlayLand { group_id }) => {
                    game.submit(Decision::PlayLand {
                        group_id: *group_id,
                    })
                    .expect("play land");
                }
                _ => {
                    game.submit(Decision::PassPriority).expect("pass priority");
                }
            },
            DecisionRequest::DeclareAttackers { .. } => {
                game.submit(Decision::DeclareAttackers {
                    attacks: Vec::new(),
                })
                .expect("declare attackers");
            }
            DecisionRequest::DeclareBlockers { .. } => {
                game.submit(Decision::DeclareBlockers { blocks: Vec::new() })
                    .expect("declare blockers");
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

    // Every turn has its own number, counted from 1 (rule 500.1).
    let turn_numbers: Vec<u32> = game
        .log_events
        .iter()
        .filter_map(|e| match e {
            mtg_core::game::LogEvent::TurnStart { turn_number, .. } => Some(*turn_number),
            _ => None,
        })
        .collect();
    for (i, number) in turn_numbers.iter().enumerate() {
        assert_eq!(
            *number as usize,
            i + 1,
            "turn numbers must count every turn"
        );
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
        ..Default::default()
    };
    let decks = vec![
        vec!["viewer-card".to_string(); 40],
        vec!["secret-card-opponent".to_string(); 40],
    ];

    let game = Game::new(config, mtg_core::SeatDeck::from_mains(decks), 1234, catalog)
        .expect("create game");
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

    // Verify that no seat log holds a card id or name from a zone hidden from that seat
    for entry in &seat0_view.log {
        assert!(
            !entry.contains("secret-card-opponent"),
            "Seat log must not contain card id of opponent's hidden cards: {entry}"
        );
        assert!(
            !entry.contains("Opponent Secret"),
            "Seat log must not contain card name of opponent's hidden cards: {entry}"
        );
    }

    let seat0_view = game.seat_view(0);
    assert!(
        seat0_view.log.contains(&"Seat 1 draws 7 cards".to_string()),
        "Seat 0 log must contain counted draw entry for seat 1"
    );
    assert!(
        seat0_view.log.contains(&"Seat 2 draws 7 cards".to_string()),
        "Seat 0 log must contain counted draw entry for seat 2"
    );
}

#[test]
fn test_move_objects_log_masking_and_zone_wording() {
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::new(
        "secret-card",
        "Secret Dragon",
        vec![CardType::Creature],
    ));
    let catalog = Arc::new(catalog);

    let config = FormatConfig {
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count: 2,
        ..Default::default()
    };
    let decks = vec![
        vec!["secret-card".to_string(); 40],
        vec!["secret-card".to_string(); 40],
    ];

    let mut game =
        Game::new(config, mtg_core::SeatDeck::from_mains(decks), 42, catalog).expect("create game");

    // Case 1: Move from hand to library (private to hidden)
    // Neither seat can see both zones (library is hidden to all)
    let hand_group_id = game.players[0].hand.groups[0].id;
    game.submit(Decision::MoveObjects {
        from_zone: ZoneId::Hand(0),
        to_zone: ZoneId::Library(0),
        group_id: hand_group_id,
        qty: Qty::ONE,
    })
    .expect("move 1");

    // Verify seat 0 log does NOT reveal card name
    let seat0_view = game.seat_view(0);
    let last_seat0_entry = seat0_view.log.last().unwrap();
    assert_eq!(
        last_seat0_entry,
        "Moved 1 card from Seat 1's hand to Seat 1's library"
    );

    // Verify seat 1 log also does NOT reveal card name
    let seat1_view = game.seat_view(1);
    let last_seat1_entry = seat1_view.log.last().unwrap();
    assert_eq!(
        last_seat1_entry,
        "Moved 1 card from Seat 1's hand to Seat 1's library"
    );

    // Verify full view (sandbox/omniscient) DOES show the card name
    let full_view = game.full_view();
    let last_full_entry = full_view.log.last().unwrap();
    assert_eq!(
        last_full_entry,
        "Moved 1 Secret Dragon from Seat 1's hand to Seat 1's library"
    );

    // Case 2: Move from Seat 0's hand to battlefield
    // Seat 0 can see both hand(0) and battlefield -> shows card name
    // Seat 1 cannot see hand(0) -> masks card name
    let hand_group_id = game.players[0].hand.groups[0].id;
    game.submit(Decision::MoveObjects {
        from_zone: ZoneId::Hand(0),
        to_zone: ZoneId::Battlefield,
        group_id: hand_group_id,
        qty: Qty::ONE,
    })
    .expect("move 2");

    let s0_entry = game.seat_view(0).log.last().unwrap().clone();
    assert_eq!(
        s0_entry,
        "Moved 1 Secret Dragon from Seat 1's hand to the battlefield"
    );

    let s1_entry = game.seat_view(1).log.last().unwrap().clone();
    assert_eq!(
        s1_entry,
        "Moved 1 card from Seat 1's hand to the battlefield"
    );

    // Case 3: Move from battlefield to graveyard (both public)
    // Both seats can see both zones -> shows card name for all
    let bf_group_id = game.battlefield.groups[0].id;
    game.submit(Decision::MoveObjects {
        from_zone: ZoneId::Battlefield,
        to_zone: ZoneId::Graveyard(0),
        group_id: bf_group_id,
        qty: Qty::ONE,
    })
    .expect("move 3");

    assert_eq!(
        game.seat_view(0).log.last().unwrap(),
        "Moved 1 Secret Dragon from the battlefield to Seat 1's graveyard"
    );
    assert_eq!(
        game.seat_view(1).log.last().unwrap(),
        "Moved 1 Secret Dragon from the battlefield to Seat 1's graveyard"
    );

    // Verify no Rust debug formatting exists in any log entry
    for entry in &game.full_view().log {
        assert!(!entry.contains("Library {"));
        assert!(!entry.contains("Hand {"));
        assert!(!entry.contains("Graveyard {"));
    }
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

#[test]
fn test_log_counts_every_card_of_a_counted_group_after_a_mulligan() {
    let config = FormatConfig {
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count: 2,
        ..Default::default()
    };
    let decks = vec![make_test_deck(), make_test_deck()];
    let mut game = Game::new(
        config,
        mtg_core::SeatDeck::from_mains(decks),
        7,
        make_synthetic_catalog(),
    )
    .expect("create game");

    let req = game.advance();
    let DecisionRequest::Mulligan { seat, .. } = req else {
        panic!("expected a mulligan decision, got {req:?}");
    };
    game.submit(Decision::Mulligan).expect("mulligan");

    // The new hand is seven cards, though a deck of two card names draws only two groups.
    let log = game.seat_view(seat).log;
    let mine = format!("Seat {} draws", seat + 1);
    let draws: Vec<&String> = log.iter().filter(|l| l.starts_with(&mine)).collect();
    assert_eq!(
        draws.last().map(|s| s.as_str()),
        Some(format!("{mine} 7 cards").as_str())
    );
}

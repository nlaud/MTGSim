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

    for seat in 0..player_count {
        check_hidden_information(&game, seat);
    }

    loop {
        let req = game.advance();
        match req {
            DecisionRequest::Mulligan { .. } => {
                game.submit(Decision::Keep).expect("keep");
            }
            DecisionRequest::LondonMulliganBottom { cards, .. } => {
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
                    bands: Vec::new(),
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

        for seat in 0..player_count {
            check_hidden_information(&game, seat);
        }
    }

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

    let replay_file = game.to_replay_file();
    let replayed = replay(&replay_file, catalog, None).expect("replay");
    let original_json = serde_json::to_string(&game.full_view()).expect("serialize original");
    let replayed_json = serde_json::to_string(&replayed.full_view()).expect("serialize replayed");
    assert_eq!(
        original_json, replayed_json,
        "Replay must produce byte-identical full view"
    );
}

fn check_hidden_information(game: &Game, viewer_seat: usize) {
    let seat_view = game.seat_view(viewer_seat);

    let mut hidden_cards_count = 0;
    for player in &game.players {
        for run in player.library.iter_top_to_bottom() {
            hidden_cards_count += run.qty.to_usize().unwrap_or(0);
        }
    }
    for (seat, player) in game.players.iter().enumerate() {
        if seat != viewer_seat {
            for group in &player.hand.groups {
                hidden_cards_count += group.qty.to_usize().unwrap_or(0);
            }
        }
    }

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
            assert!(hand.is_none() || hand.unwrap().is_null());
        }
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

    let hand_group_id = game.players[0].hand.groups[0].id;
    game.submit(Decision::MoveObjects {
        from_zone: ZoneId::Hand(0),
        to_zone: ZoneId::Library(0),
        group_id: hand_group_id,
        qty: Qty::ONE,
    })
    .expect("move 1");

    let seat0_view = game.seat_view(0);
    let last_seat0_entry = seat0_view.log.last().unwrap();
    assert_eq!(
        last_seat0_entry,
        "Moved 1 card from Seat 1's hand to Seat 1's library"
    );

    let seat1_view = game.seat_view(1);
    let last_seat1_entry = seat1_view.log.last().unwrap();
    assert_eq!(
        last_seat1_entry,
        "Moved 1 card from Seat 1's hand to Seat 1's library"
    );

    let full_view = game.full_view();
    let last_full_entry = full_view.log.last().unwrap();
    assert_eq!(
        last_full_entry,
        "Moved 1 Secret Dragon from Seat 1's hand to Seat 1's library"
    );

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

    let log = game.seat_view(seat).log;
    let mine = format!("Seat {} draws", seat + 1);
    let draws: Vec<&String> = log.iter().filter(|l| l.starts_with(&mine)).collect();
    assert_eq!(
        draws.last().map(|s| s.as_str()),
        Some(format!("{mine} 7 cards").as_str())
    );
}

#[test]
fn test_controlled_player_face_down_visibility() {
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::new(
        "test-morph",
        "Test Morph",
        vec![CardType::Creature],
    ));
    catalog.add(CardDef::new(
        "test-exile-secret",
        "Test Exile Secret",
        vec![CardType::Creature],
    ));
    let catalog = Arc::new(catalog);

    let config = FormatConfig {
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count: 3,
        ..Default::default()
    };
    let decks = vec![
        vec!["test-morph".to_string(); 40],
        vec!["test-morph".to_string(); 40],
        vec!["test-morph".to_string(); 40],
    ];
    let mut game =
        Game::new(config, mtg_core::SeatDeck::from_mains(decks), 1, catalog).expect("create game");

    let mut perm = mtg_core::ObjectState::new_card("test-morph", mtg_core::PlayerId(1));
    perm.face_down = true;
    let perm_gid = game.gen_group_id();
    game.battlefield
        .insert(perm, Qty::ONE, mtg_core::PilePin::Unpinned, perm_gid);

    let mut exiled = mtg_core::ObjectState::new_card("test-exile-secret", mtg_core::PlayerId(1));
    exiled.face_down = true;
    exiled.face_down_viewers = vec![mtg_core::PlayerId(1)];
    let exiled_gid = game.gen_group_id();
    game.exile
        .insert(exiled, Qty::ONE, mtg_core::PilePin::Unpinned, exiled_gid);

    game.player_control = vec![None, Some(0), None];

    let controller_view = game.seat_view(0);
    let perm_view = controller_view
        .battlefield
        .iter()
        .find(|g| g.id == perm_gid)
        .expect("face-down permanent in view");
    assert_eq!(
        perm_view.state.kind,
        Some(mtg_core::ObjectKind::Card("test-morph".to_string())),
        "controlling player must see controlled player's face-down permanent"
    );

    let exiled_view = controller_view
        .exile
        .iter()
        .find(|g| g.id == exiled_gid)
        .expect("face-down exiled card in view");
    assert_eq!(
        exiled_view.state.kind,
        Some(mtg_core::ObjectKind::Card("test-exile-secret".to_string())),
        "controlling player must see face-down exiled cards the controlled player can look at"
    );

    let third_view = game.seat_view(2);
    assert_eq!(
        third_view
            .battlefield
            .iter()
            .find(|g| g.id == perm_gid)
            .unwrap()
            .state
            .kind,
        None,
        "non-controlling seat must not see seat 2's face-down permanent"
    );
    assert_eq!(
        third_view
            .exile
            .iter()
            .find(|g| g.id == exiled_gid)
            .unwrap()
            .state
            .kind,
        None,
        "non-controlling seat must not see seat 2's face-down exiled card"
    );
}

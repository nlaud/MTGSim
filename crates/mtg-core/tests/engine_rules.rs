use mtg_core::{
    CardDef, CardType, Decision, DecisionError, DecisionRequest, FormatConfig, Game, GroupId, Qty,
    SimpleCatalog, TokenDef, ZoneId, replay,
};
use std::sync::Arc;

fn catalog() -> Arc<SimpleCatalog> {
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

fn deck() -> Vec<String> {
    let mut deck = vec!["test-forest".to_string(); 20];
    deck.extend(vec!["test-bear".to_string(); 20]);
    deck
}

fn new_game(players: usize, seed: u64) -> Game {
    let config = FormatConfig {
        player_count: players,
        ..FormatConfig::default()
    };
    Game::new(config, vec![deck(); players], seed, catalog()).expect("game")
}

fn token() -> TokenDef {
    TokenDef::new(
        "Test Bear Token",
        vec![CardType::Creature],
        Some(2),
        Some(2),
    )
}

/// Keeps every hand and advances to the first non-mulligan request.
fn keep_all(game: &mut Game) -> DecisionRequest {
    loop {
        match game.advance() {
            DecisionRequest::Mulligan { .. } => game.submit(Decision::Keep).unwrap(),
            other => return other,
        }
    }
}

#[test]
fn mulligan_replay_is_exact_and_bottoms_cards() {
    let mut game = new_game(2, 77);
    // The first seat to decide mulligans twice, then keeps.
    let mut mulligans = 0;
    loop {
        match game.advance() {
            DecisionRequest::Mulligan { seat, .. } => {
                if seat == game.starting_player && mulligans < 2 {
                    mulligans += 1;
                    game.submit(Decision::Mulligan).unwrap();
                } else {
                    game.submit(Decision::Keep).unwrap();
                }
            }
            DecisionRequest::LondonMulliganBottom { count, cards, seat } => {
                assert_eq!(seat, game.starting_player);
                assert_eq!(count, 2);
                // A wrong count is refused and changes nothing.
                let before = serde_json::to_string(&game.full_view()).unwrap();
                let err = game
                    .submit(Decision::LondonMulliganBottom {
                        card_ids: vec![cards[0]],
                    })
                    .unwrap_err();
                assert!(matches!(err, DecisionError::InvalidDecision(_)));
                assert_eq!(before, serde_json::to_string(&game.full_view()).unwrap());
                // Ids outside the offered cards are refused.
                assert!(
                    game.submit(Decision::LondonMulliganBottom {
                        card_ids: vec![GroupId(999_999), GroupId(999_998)],
                    })
                    .is_err()
                );
                // Bottom the first two offered groups, or one group twice when it holds two.
                let attempt = vec![cards[0]; count];
                if game
                    .submit(Decision::LondonMulliganBottom { card_ids: attempt })
                    .is_err()
                {
                    game.submit(Decision::LondonMulliganBottom {
                        card_ids: cards.iter().copied().take(count).collect(),
                    })
                    .unwrap();
                }
            }
            _ => break,
        }
    }
    assert_eq!(mulligans, 2);
    let seat = game.starting_player;
    assert_eq!(game.players[seat].hand.total_count(), Qty::from(5));

    let json = serde_json::to_string(&game.to_replay_file()).unwrap();
    let parsed = serde_json::from_str(&json).unwrap();
    let replayed = replay(&parsed, catalog(), None).unwrap();
    assert_eq!(
        serde_json::to_string(&game.full_view()).unwrap(),
        serde_json::to_string(&replayed.full_view()).unwrap()
    );

    // Rewinding stops after the requested number of decisions.
    let early = replay(&parsed, catalog(), Some(1)).unwrap();
    assert_eq!(early.decision_log.len(), 1);
}

#[test]
fn sandbox_commands_replay_exactly_and_failures_leave_no_trace() {
    let mut game = new_game(2, 5);
    keep_all(&mut game);
    game.submit(Decision::CreateTokens {
        seat: 0,
        definition: token(),
        qty: Qty::from(1_000_000_000_000i64),
    })
    .unwrap();
    game.advance();
    let group = game.battlefield.groups[0].id;

    // Rejected sandbox commands change nothing and do not enter the log.
    let before = serde_json::to_string(&game.full_view()).unwrap();
    let log_len = game.decision_log.len();
    let ids_before = game.next_group_id;
    for bad in [
        Decision::MoveObjects {
            from_zone: ZoneId::Battlefield,
            to_zone: ZoneId::Hand(9),
            group_id: group,
            qty: Qty::from(5),
        },
        Decision::MoveObjects {
            from_zone: ZoneId::Battlefield,
            to_zone: ZoneId::Exile,
            group_id: group,
            qty: Qty::from(-3),
        },
        Decision::MoveObjects {
            from_zone: ZoneId::Battlefield,
            to_zone: ZoneId::Exile,
            group_id: group,
            qty: Qty::from(2_000_000_000_000i64),
        },
        Decision::CreateTokens {
            seat: 0,
            definition: token(),
            qty: Qty::from(0),
        },
    ] {
        assert!(game.submit(bad).is_err());
    }
    assert_eq!(before, serde_json::to_string(&game.full_view()).unwrap());
    assert_eq!(log_len, game.decision_log.len());
    assert_eq!(ids_before, game.next_group_id);

    game.submit(Decision::MoveObjects {
        from_zone: ZoneId::Battlefield,
        to_zone: ZoneId::Exile,
        group_id: group,
        qty: Qty::from(1_000),
    })
    .unwrap();
    game.advance();
    game.submit(Decision::SetLife {
        seat: 1,
        life: Qty::from(7),
    })
    .unwrap();
    game.advance();

    let replayed = replay(&game.to_replay_file(), catalog(), None).unwrap();
    assert_eq!(
        serde_json::to_string(&game.full_view()).unwrap(),
        serde_json::to_string(&replayed.full_view()).unwrap()
    );
    assert_eq!(replayed.players[1].life, Qty::from(7));
    // Tokens that left the battlefield ceased to exist (rule 111.7).
    assert_eq!(replayed.exile.total_count(), Qty::ZERO);
    assert_eq!(
        replayed.battlefield.total_count(),
        Qty::from(999_999_999_000i64)
    );

    // Pinning one member of the huge group splits it off in O(1).
    let pinned = game.pin(ZoneId::Battlefield, group).expect("pin one");
    assert_ne!(pinned, group);
    assert_eq!(game.battlefield.groups.len(), 2);
}

#[test]
fn tokens_cease_to_exist_after_leaving_the_battlefield() {
    let mut game = new_game(2, 9);
    keep_all(&mut game);
    game.submit(Decision::CreateTokens {
        seat: 0,
        definition: token(),
        qty: Qty::from(4),
    })
    .unwrap();
    game.advance();
    let group = game.battlefield.groups[0].id;
    let hand_before = game.players[0].hand.total_count();
    game.submit(Decision::MoveObjects {
        from_zone: ZoneId::Battlefield,
        to_zone: ZoneId::Hand(0),
        group_id: group,
        qty: Qty::from(4),
    })
    .unwrap();
    // Last known information remembers the old object (rule 400.7).
    assert!(game.lki.get(group).is_some());
    game.advance();
    assert!(game.battlefield.groups.is_empty());
    assert_eq!(game.players[0].hand.total_count(), hand_before);
}

#[test]
fn a_player_with_no_life_loses_and_the_rest_play_on() {
    let mut game = new_game(3, 21);
    keep_all(&mut game);
    game.submit(Decision::SetLife {
        seat: 1,
        life: Qty::from(0),
    })
    .unwrap();
    // Two players remain, so the game continues and seat 1 never gets priority.
    for _ in 0..150 {
        match game.advance() {
            DecisionRequest::Priority { seat, .. } => {
                assert_ne!(seat, 1);
                game.submit(Decision::PassPriority).unwrap();
            }
            DecisionRequest::DiscardToHandSize { seat, count, cards } => {
                assert_ne!(seat, 1);
                game.submit(Decision::Discard {
                    card_ids: vec![cards[0]; count],
                })
                .unwrap();
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    assert!(game.players[1].lost);
    assert!(game.turn_number > 2);

    game.submit(Decision::SetLife {
        seat: 2,
        life: Qty::from(-1),
    })
    .unwrap();
    match game.advance() {
        DecisionRequest::GameOver(over) => assert_eq!(over.winner, Some(0)),
        other => panic!("expected game over, got {other:?}"),
    }
}

#[test]
fn drawing_from_an_empty_library_loses() {
    let config = FormatConfig::default();
    let decks = vec![vec!["test-forest".to_string(); 7], deck()];
    let mut game = Game::new(config, decks, 3, catalog()).unwrap();
    keep_all(&mut game);
    for _ in 0..200 {
        match game.advance() {
            DecisionRequest::Priority { .. } => game.submit(Decision::PassPriority).unwrap(),
            DecisionRequest::DiscardToHandSize { count, cards, .. } => game
                .submit(Decision::Discard {
                    card_ids: vec![cards[0]; count],
                })
                .unwrap(),
            DecisionRequest::GameOver(over) => {
                assert_eq!(over.winner, Some(1));
                return;
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    panic!("the short-library player never lost");
}

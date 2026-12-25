use mtg_core::{
    CardDef, CardType, Decision, DecisionError, DecisionRequest, FormatConfig, Game, GroupId,
    PriorityAction, Qty, SimpleCatalog, Step, TokenDef, ZoneId, replay,
};
use mtg_ir::card_face::CardFace;
use mtg_ir::mana::ManaCost;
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
    Game::new(
        config,
        mtg_core::SeatDeck::from_mains(vec![deck(); players]),
        seed,
        catalog(),
    )
    .expect("game")
}

fn token() -> TokenDef {
    TokenDef::new(
        "Test Bear Token",
        vec![CardType::Creature],
        Some(2),
        Some(2),
    )
}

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
                let before = serde_json::to_string(&game.full_view()).unwrap();
                let err = game
                    .submit(Decision::LondonMulliganBottom {
                        card_ids: vec![cards[0]],
                    })
                    .unwrap_err();
                assert!(matches!(err, DecisionError::InvalidDecision(_)));
                assert_eq!(before, serde_json::to_string(&game.full_view()).unwrap());
                assert!(
                    game.submit(Decision::LondonMulliganBottom {
                        card_ids: vec![GroupId(999_999), GroupId(999_998)],
                    })
                    .is_err()
                );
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
    assert_eq!(replayed.exile.total_count(), Qty::ZERO);
    assert_eq!(
        replayed.battlefield.total_count(),
        Qty::from(999_999_999_000i64)
    );

    let pinned = game
        .split_and_pin_one(ZoneId::Battlefield, group)
        .expect("pin one");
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
            DecisionRequest::DeclareAttackers { .. } => {
                game.submit(Decision::DeclareAttackers {
                    attacks: Vec::new(),
                    bands: Vec::new(),
                })
                .unwrap();
            }
            DecisionRequest::DeclareBlockers { .. } => {
                game.submit(Decision::DeclareBlockers { blocks: Vec::new() })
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
    let mut game = Game::new(config, mtg_core::SeatDeck::from_mains(decks), 3, catalog()).unwrap();
    keep_all(&mut game);
    for _ in 0..200 {
        match game.advance() {
            DecisionRequest::Priority { .. } => game.submit(Decision::PassPriority).unwrap(),
            DecisionRequest::DiscardToHandSize { count, cards, .. } => game
                .submit(Decision::Discard {
                    card_ids: vec![cards[0]; count],
                })
                .unwrap(),
            DecisionRequest::DeclareAttackers { .. } => game
                .submit(Decision::DeclareAttackers {
                    attacks: Vec::new(),
                    bands: Vec::new(),
                })
                .unwrap(),
            DecisionRequest::DeclareBlockers { .. } => game
                .submit(Decision::DeclareBlockers { blocks: Vec::new() })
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

#[test]
fn priority_lists_only_legal_actions() {
    let mut game = new_game(2, 5);
    let mut request = keep_all(&mut game);
    let mut saw_land_play = false;
    let mut saw_empty_main = false;

    for _ in 0..400 {
        let DecisionRequest::Priority { seat, actions, .. } = request.clone() else {
            if let DecisionRequest::DiscardToHandSize { cards, count, .. } = request {
                game.submit(Decision::Discard {
                    card_ids: cards.into_iter().take(count).collect(),
                })
                .unwrap();
                request = game.advance();
                continue;
            }
            if let DecisionRequest::DeclareAttackers { .. } = request {
                game.submit(Decision::DeclareAttackers {
                    attacks: Vec::new(),
                    bands: Vec::new(),
                })
                .unwrap();
                request = game.advance();
                continue;
            }
            if let DecisionRequest::DeclareBlockers { .. } = request {
                game.submit(Decision::DeclareBlockers { blocks: Vec::new() })
                    .unwrap();
                request = game.advance();
                continue;
            }
            break;
        };
        assert_eq!(actions, game.legal_priority_actions(seat));

        let main = matches!(game.step, Step::PreCombatMain | Step::PostCombatMain);
        if !main || seat != game.active_player {
            assert!(
                actions.is_empty(),
                "no actions outside the active main phase"
            );
        }

        match actions.first() {
            Some(PriorityAction::PlayLand { group_id }) => {
                saw_land_play = true;
                game.submit(Decision::PlayLand {
                    group_id: *group_id,
                })
                .unwrap();
                let next = game.advance();
                let DecisionRequest::Priority { actions, .. } = &next else {
                    panic!("priority returns to the player after a land play");
                };
                assert!(actions.is_empty());
                saw_empty_main = true;
                request = next;
            }
            _ => {
                game.submit(Decision::PassPriority).unwrap();
                request = game.advance();
            }
        }
    }

    assert!(saw_land_play && saw_empty_main);
}

#[test]
fn mulligans_alternate_between_players_in_rounds() {
    let mut game = new_game(2, 11);
    let first = game.starting_player;
    let second = (first + 1) % 2;
    let hand = |game: &Game, seat: usize| game.players[seat].hand.groups.clone();

    let expect_mulligan = |req: DecisionRequest, seat: usize, count: u32| match req {
        DecisionRequest::Mulligan {
            seat: s,
            mulligan_count,
            ..
        } => {
            assert_eq!((s, mulligan_count), (seat, count));
        }
        other => panic!("expected a mulligan choice for seat {seat}, got {other:?}"),
    };

    expect_mulligan(game.advance(), first, 0);
    let first_hand = hand(&game, first);
    game.submit(Decision::Mulligan).unwrap();
    expect_mulligan(game.advance(), second, 0);
    assert_eq!(
        hand(&game, first),
        first_hand,
        "the new hand waits for the round to end"
    );
    game.submit(Decision::Mulligan).unwrap();

    expect_mulligan(game.advance(), first, 1);
    assert_ne!(hand(&game, first), first_hand);
    assert_eq!(game.players[first].hand.total_count(), Qty::from(7));
    game.submit(Decision::Keep).unwrap();
    expect_mulligan(game.advance(), second, 1);
    game.submit(Decision::Mulligan).unwrap();

    expect_mulligan(game.advance(), second, 2);
    game.submit(Decision::Keep).unwrap();

    match game.advance() {
        DecisionRequest::LondonMulliganBottom { seat, count, .. } => {
            assert_eq!((seat, count), (first, 1));
        }
        other => panic!("expected the bottom choice, got {other:?}"),
    }
}

#[test]
fn rule_305_6_unsupported_land_with_basic_type_has_intrinsic_mana_ability() {
    let face = CardFace::inert_typed(
        "Test Unsupported Forest",
        None,
        vec![CardType::Land],
        Vec::new(),
        vec!["Forest".to_string()],
        None,
        None,
        None,
        None,
    );
    assert!(face.is_land());
    assert_eq!(face.abilities.len(), 1);
    match &face.abilities[0] {
        mtg_ir::ability::Ability::Activated {
            costs,
            effects,
            is_mana_ability,
            ..
        } => {
            assert!(is_mana_ability);
            assert_eq!(*costs, vec![mtg_ir::cost::Cost::Tap]);
            match &effects[0] {
                mtg_ir::effect::Effect::AddMana { mana, .. } => {
                    assert_eq!(
                        *mana,
                        mtg_ir::mana_production::ManaProduction::Fixed(ManaCost {
                            green: 1,
                            ..Default::default()
                        })
                    );
                }
                other => panic!("expected AddMana effect, got {other:?}"),
            }
        }
        other => panic!("expected activated mana ability, got {other:?}"),
    }
}

#[test]
fn rule_305_1_and_601_2_unsupported_cards_can_be_played_or_cast() {
    let land_face = CardFace::inert_typed(
        "Test Unsupported Land",
        None,
        vec![CardType::Land],
        Vec::new(),
        vec!["Plains".to_string()],
        None,
        None,
        None,
        None,
    );
    let creature_face = CardFace::inert_typed(
        "Test Unsupported Creature",
        Some(ManaCost {
            generic: 1,
            ..Default::default()
        }),
        vec![CardType::Creature],
        Vec::new(),
        vec!["Beast".to_string()],
        Some(3),
        Some(2),
        None,
        None,
    );

    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::with_faces(
        "test-land",
        mtg_ir::CardLayout::Normal,
        vec![land_face],
    ));
    cat.add(CardDef::with_faces(
        "test-critter",
        mtg_ir::CardLayout::Normal,
        vec![creature_face],
    ));
    let cat_arc = Arc::new(cat);

    let deck = vec![
        "test-land".to_string(),
        "test-critter".to_string(),
        "test-land".to_string(),
        "test-critter".to_string(),
        "test-land".to_string(),
        "test-critter".to_string(),
        "test-land".to_string(),
    ];

    let mut game = Game::new(
        FormatConfig {
            player_count: 2,
            ..FormatConfig::default()
        },
        mtg_core::SeatDeck::from_mains(vec![deck.clone(), deck]),
        42,
        cat_arc,
    )
    .expect("game");

    let mut req = keep_all(&mut game);
    let mut saw_play_land = false;
    let mut land_group_id = None;

    for _ in 0..10 {
        match req {
            DecisionRequest::Priority { actions, .. } => {
                if let Some(PriorityAction::PlayLand { group_id, .. }) = actions
                    .iter()
                    .find(|a| matches!(a, PriorityAction::PlayLand { .. }))
                {
                    saw_play_land = true;
                    land_group_id = Some(*group_id);
                    break;
                }
                game.submit(Decision::PassPriority).unwrap();
                req = game.advance();
            }
            _ => {
                game.submit(Decision::PassPriority).unwrap();
                req = game.advance();
            }
        }
    }

    assert!(
        saw_play_land,
        "expected PlayLand action in precombat main phase for unsupported land"
    );

    game.submit(Decision::PlayLand {
        group_id: land_group_id.unwrap(),
    })
    .unwrap();

    let bf_lands = game
        .battlefield
        .groups
        .iter()
        .filter(|g| matches!(&g.state.kind, mtg_core::ObjectKind::Card(id) if id == "test-land"))
        .count();
    assert_eq!(bf_lands, 1, "unsupported land should be on battlefield");

    let land_group = game
        .battlefield
        .groups
        .iter()
        .find(|g| matches!(&g.state.kind, mtg_core::ObjectKind::Card(id) if id == "test-land"))
        .unwrap();
    assert_eq!(land_group.state.controller, mtg_core::PlayerId(0));
}

#[test]
fn views_carry_each_life_change_until_the_next_update_clears_them() {
    let mut game = new_game(2, 9);
    keep_all(&mut game);
    for (seat, life) in [(1, 7), (0, 25)] {
        game.submit(Decision::SetLife {
            seat,
            life: Qty::from(life),
        })
        .unwrap();
        game.advance();
    }
    let changes: Vec<(usize, Qty)> = game
        .full_view()
        .life_changes
        .into_iter()
        .map(|c| (c.player, c.delta))
        .collect();
    assert_eq!(changes, vec![(1, Qty::from(-13)), (0, Qty::from(5))]);
    assert_eq!(game.seat_view(1).life_changes.len(), 2);

    game.clear_life_changes();
    assert!(game.full_view().life_changes.is_empty());
}

#[test]
fn cards_of_other_games_in_the_catalog_do_not_change_a_game() {
    let play = |catalog: SimpleCatalog| {
        let deck = vec!["test-forest".to_string(); 40];
        let decks = mtg_core::SeatDeck::from_mains(vec![deck; 2]);
        let config = FormatConfig::default();
        let mut game = Game::new(config, decks, 7, Arc::new(catalog)).expect("game");
        let mut states = Vec::new();
        while game.turn_number < 6 {
            let request = game.advance();
            let decision = match &request {
                DecisionRequest::Mulligan { .. } => Decision::Keep,
                DecisionRequest::Priority { actions, .. } => actions
                    .iter()
                    .find_map(|action| match action {
                        PriorityAction::PlayLand { group_id } => Some(Decision::PlayLand {
                            group_id: *group_id,
                        }),
                        _ => None,
                    })
                    .unwrap_or(Decision::PassPriority),
                DecisionRequest::DiscardToHandSize { count, cards, .. } => Decision::Discard {
                    card_ids: vec![cards[0]; *count],
                },
                _ => Decision::PassPriority,
            };
            game.submit(decision).expect("legal decision");
            states.push(serde_json::to_string(&game.battlefield).expect("battlefield"));
        }
        assert!(game.battlefield.total_count() > Qty::ONE);
        states
    };
    let forest = || CardDef::new("test-forest", "Test Forest", vec![CardType::Land]);
    let mut own = SimpleCatalog::new();
    own.add(forest());
    let mut shared = SimpleCatalog::new();
    shared.add(forest());
    let mut hero = CardFace {
        name: "Test Hero".to_string(),
        card_types: vec![CardType::Creature],
        ..CardFace::default()
    };
    hero.abilities = vec![mtg_ir::Ability::Activated {
        costs: Vec::new(),
        effects: Vec::new(),
        is_mana_ability: false,
        restrictions: Vec::new(),
        keyword: Some(mtg_ir::KeywordId::PowerUp),
    }];
    shared.add(CardDef::from_face("test-hero", hero));
    assert_eq!(play(own), play(shared));
}

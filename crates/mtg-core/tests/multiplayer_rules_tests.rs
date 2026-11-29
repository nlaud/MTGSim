use mtg_core::{
    CardDef, CardType, Decision, DecisionError, DecisionRequest, FormatConfig, FreeMulligan, Game,
    Group, ObjectState, PlayerId, Qty, SimpleCatalog, Step,
};
use mtg_ir::effect::Effect;
use mtg_ir::filter::TargetController;
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::{Ability, CardFace, Filter, PlayerRef};
use std::sync::Arc;

fn catalog() -> Arc<SimpleCatalog> {
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::new(
        "test-forest",
        "Test Forest",
        vec![CardType::Land],
    ));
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
    let mut shock_opponents = CardDef::new(
        "test-opponents-blast",
        "Test Opponents Blast",
        vec![CardType::Instant],
    );
    shock_opponents
        .face
        .abilities
        .push(Ability::Spell(vec![Effect::LoseLife {
            player: PlayerRef::Each(Filter::Controller(TargetController::Opponent)),
            amount: Value::Fixed(Qty::from(2)),
        }]));
    catalog.add(shock_opponents);

    let pw = CardDef::new("test-walker", "Test Walker", vec![CardType::Planeswalker]);
    catalog.add(pw);

    let battle = CardDef::new("test-battle", "Test Battle", vec![CardType::Battle]);
    catalog.add(battle);

    Arc::new(catalog)
}

fn deck() -> Vec<String> {
    let mut deck = vec!["test-forest".to_string(); 30];
    deck.extend(vec!["test-bear".to_string(); 30]);
    deck
}

fn make_game(players: usize, free_mulligan: FreeMulligan, attack_multiple: bool) -> Game {
    let config = FormatConfig {
        player_count: players,
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        free_mulligan,
        attack_multiple_players: attack_multiple,
        commander: None,
    };
    Game::new(config, vec![deck(); players], 42, catalog()).expect("new game")
}

#[test]
fn rule_103_5c_first_mulligan_free_in_multiplayer() {
    let mut game = make_game(3, FreeMulligan::Multiplayer, true);
    let first = game.starting_player;

    // Advance to first mulligan decision
    let req = game.advance();
    assert_eq!(
        req,
        DecisionRequest::Mulligan {
            seat: first,
            mulligan_count: 0,
        }
    );

    // Seat first takes 1st mulligan
    game.submit(Decision::Mulligan).expect("mulligan 1");

    // Other two seats keep
    for _ in 0..2 {
        let req = game.advance();
        assert!(matches!(req, DecisionRequest::Mulligan { .. }));
        game.submit(Decision::Keep).expect("keep");
    }

    // Now round 2: first seat decides on their redrawn hand (mulligan_count: 1)
    let req = game.advance();
    assert_eq!(
        req,
        DecisionRequest::Mulligan {
            seat: first,
            mulligan_count: 1,
        }
    );
    // They keep this hand. Because it was their first mulligan in multiplayer,
    // they owe 0 cards to bottom (rule 103.5c).
    game.submit(Decision::Keep).expect("keep");

    // The game transitions to Play without asking LondonMulliganBottom for seat first
    let req = game.advance();
    assert!(
        !matches!(req, DecisionRequest::LondonMulliganBottom { .. }),
        "first mulligan in 3-player game should be free, got {req:?}"
    );
}

#[test]
fn rule_103_5c_first_mulligan_not_free_in_two_player() {
    let mut game = make_game(2, FreeMulligan::Multiplayer, true);
    let first = game.starting_player;

    // Seat first mulligans
    let req = game.advance();
    assert_eq!(
        req,
        DecisionRequest::Mulligan {
            seat: first,
            mulligan_count: 0,
        }
    );
    game.submit(Decision::Mulligan).expect("mulligan");

    // Seat second keeps
    let req = game.advance();
    assert!(matches!(req, DecisionRequest::Mulligan { .. }));
    game.submit(Decision::Keep).expect("keep");

    // Seat first keeps redrawn hand
    let req = game.advance();
    assert_eq!(
        req,
        DecisionRequest::Mulligan {
            seat: first,
            mulligan_count: 1,
        }
    );
    game.submit(Decision::Keep).expect("keep");

    // In a 2-player game with Multiplayer setting, first mulligan is NOT free:
    // they owe 1 card to bottom.
    let req = game.advance();
    match req {
        DecisionRequest::LondonMulliganBottom { seat, count, .. } => {
            assert_eq!(seat, first);
            assert_eq!(count, 1);
        }
        other => panic!("expected LondonMulliganBottom for seat {first}, got {other:?}"),
    }
}

#[test]
fn rule_903_12g_first_mulligan_always_free() {
    let mut game = make_game(2, FreeMulligan::Always, true);

    // Seat first mulligans
    game.advance();
    game.submit(Decision::Mulligan).expect("mulligan");

    // Seat second keeps
    game.advance();
    game.submit(Decision::Keep).expect("keep");

    // Seat first keeps
    game.advance();
    game.submit(Decision::Keep).expect("keep");

    // With FreeMulligan::Always, 1st mulligan is free even in 2-player game
    let req = game.advance();
    assert!(
        !matches!(req, DecisionRequest::LondonMulliganBottom { .. }),
        "Always free mulligan should not bottom cards on first mulligan, got {req:?}"
    );
}

#[test]
fn rule_103_5c_mulligan_never_free() {
    let mut game = make_game(4, FreeMulligan::Never, true);
    let first = game.starting_player;

    // Seat first mulligans
    game.advance();
    game.submit(Decision::Mulligan).expect("mulligan");

    // Seats 2, 3, 4 keep
    for _ in 0..3 {
        game.advance();
        game.submit(Decision::Keep).expect("keep");
    }

    // Seat first keeps
    game.advance();
    game.submit(Decision::Keep).expect("keep");

    // With FreeMulligan::Never, owes 1 card to bottom even with 4 players
    let req = game.advance();
    match req {
        DecisionRequest::LondonMulliganBottom { seat, count, .. } => {
            assert_eq!(seat, first);
            assert_eq!(count, 1);
        }
        other => panic!("expected LondonMulliganBottom, got {other:?}"),
    }
}

#[test]
fn rule_802_1_attack_multiple_players_allowed() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    // Skip to Play stage and declare attackers step on Seat 0's turn
    game.stage = mtg_core::GameStage::Play;
    game.active_player = 0;
    game.turn_number = 1;
    game.step = Step::DeclareAttackers;
    game.declared_attackers_this_step = false;
    game.pending_request = None;

    // Put 3 bears on Seat 0 battlefield
    let b1 = game.gen_group_id();
    let mut s1 = ObjectState::new_card("test-bear", PlayerId(0));
    s1.summoning_sick = false;
    game.battlefield.insert(s1, Qty::ONE, true, b1);

    let b2 = game.gen_group_id();
    let mut s2 = ObjectState::new_card("test-bear", PlayerId(0));
    s2.summoning_sick = false;
    game.battlefield.insert(s2, Qty::ONE, true, b2);

    let b3 = game.gen_group_id();
    let mut s3 = ObjectState::new_card("test-bear", PlayerId(0));
    s3.summoning_sick = false;
    game.battlefield.insert(s3, Qty::ONE, true, b3);

    let req = game.advance();
    let DecisionRequest::DeclareAttackers {
        legal_attackers,
        defenders,
        ..
    } = req
    else {
        panic!("expected DeclareAttackers, got {req:?}");
    };
    assert!(legal_attackers.contains(&b1));
    assert!(legal_attackers.contains(&b2));
    assert!(legal_attackers.contains(&b3));
    assert!(defenders.contains(&mtg_core::AttackTarget::Player(1)));
    assert!(defenders.contains(&mtg_core::AttackTarget::Player(2)));
    assert!(defenders.contains(&mtg_core::AttackTarget::Player(3)));

    // Attack Seat 1 with b1, Seat 2 with b2, Seat 3 with b3
    let attacks = vec![
        (b1, Qty::ONE, mtg_core::AttackTarget::Player(1)),
        (b2, Qty::ONE, mtg_core::AttackTarget::Player(2)),
        (b3, Qty::ONE, mtg_core::AttackTarget::Player(3)),
    ];
    game.submit(Decision::DeclareAttackers { attacks })
        .expect("multiple attacks allowed");
    assert_eq!(game.attacks.len(), 3);
}

#[test]
fn rule_802_1_attack_multiple_players_rejected_when_disabled() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, false);
    game.stage = mtg_core::GameStage::Play;
    game.active_player = 0;
    game.turn_number = 1;
    game.step = Step::DeclareAttackers;
    game.declared_attackers_this_step = false;
    game.pending_request = None;

    let b1 = game.gen_group_id();
    let mut s1 = ObjectState::new_card("test-bear", PlayerId(0));
    s1.summoning_sick = false;
    game.battlefield.insert(s1, Qty::ONE, true, b1);

    let b2 = game.gen_group_id();
    let mut s2 = ObjectState::new_card("test-bear", PlayerId(0));
    s2.summoning_sick = false;
    game.battlefield.insert(s2, Qty::ONE, true, b2);

    let pw = game.gen_group_id();
    let mut pw_state = ObjectState::new_card("test-walker", PlayerId(1));
    pw_state.counters.insert(CounterKind::Loyalty, Qty::from(4));
    game.battlefield.insert(pw_state, Qty::ONE, true, pw);

    let _req = game.advance();

    // Attacking Seat 1 and Seat 2 is rejected
    let mixed_attacks = vec![
        (b1, Qty::ONE, mtg_core::AttackTarget::Player(1)),
        (b2, Qty::ONE, mtg_core::AttackTarget::Player(2)),
    ];
    let err = game
        .submit(Decision::DeclareAttackers {
            attacks: mixed_attacks,
        })
        .unwrap_err();
    assert!(matches!(err, DecisionError::InvalidDecision(_)));

    // Attacking Seat 1 and Seat 1's planeswalker is accepted (same defending player)
    let single_defender_attacks = vec![
        (b1, Qty::ONE, mtg_core::AttackTarget::Player(1)),
        (b2, Qty::ONE, mtg_core::AttackTarget::Planeswalker(pw)),
    ];
    game.submit(Decision::DeclareAttackers {
        attacks: single_defender_attacks,
    })
    .expect("single defender attacks allowed");
    assert_eq!(game.attacks.len(), 2);
}

#[test]
fn rule_802_2_defenders_list_all_opponents_planeswalkers_and_battles() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;
    game.active_player = 0;
    game.turn_number = 1;
    game.step = Step::DeclareAttackers;
    game.declared_attackers_this_step = false;
    game.pending_request = None;

    // Attacker
    let b1 = game.gen_group_id();
    let mut s1 = ObjectState::new_card("test-bear", PlayerId(0));
    s1.summoning_sick = false;
    game.battlefield.insert(s1, Qty::ONE, true, b1);

    // Planeswalker controlled by seat 2
    let pw_id = game.gen_group_id();
    let mut pw_state = ObjectState::new_card("test-walker", PlayerId(2));
    pw_state.counters.insert(CounterKind::Loyalty, Qty::from(4));
    game.battlefield.insert(pw_state, Qty::ONE, true, pw_id);

    // Battle cast by seat 0, protected by seat 3
    let battle_id = game.gen_group_id();
    let mut battle_state = ObjectState::new_card("test-battle", PlayerId(0));
    battle_state.protector = Some(3);
    battle_state
        .counters
        .insert(CounterKind::Defense, Qty::from(4));
    game.battlefield
        .insert(battle_state, Qty::ONE, true, battle_id);

    let req = game.advance();
    let DecisionRequest::DeclareAttackers { defenders, .. } = req else {
        panic!("expected DeclareAttackers, got {req:?}");
    };
    assert!(defenders.contains(&mtg_core::AttackTarget::Player(1)));
    assert!(defenders.contains(&mtg_core::AttackTarget::Player(2)));
    assert!(defenders.contains(&mtg_core::AttackTarget::Player(3)));
    assert!(defenders.contains(&mtg_core::AttackTarget::Planeswalker(pw_id)));
    assert!(defenders.contains(&mtg_core::AttackTarget::Battle(battle_id)));
}

#[test]
fn rule_104_3a_concede_at_any_time() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;
    game.active_player = 0;
    game.priority_player = Some(0);

    // Seat 2 concedes while Seat 0 has priority
    game.submit(Decision::Concede { seat: 2 })
        .expect("concede seat 2");
    assert!(game.players[2].lost);
    assert_eq!(
        game.decision_log.last(),
        Some(&Decision::Concede { seat: 2 })
    );

    // Game is not over: seats 0, 1, 3 still alive
    assert!(matches!(game.stage, mtg_core::GameStage::Play));

    // Seat 2 cannot concede again
    let err = game.submit(Decision::Concede { seat: 2 }).unwrap_err();
    assert!(matches!(err, DecisionError::InvalidDecision(_)));

    // Seat 3 concedes
    game.submit(Decision::Concede { seat: 3 })
        .expect("concede seat 3");
    assert!(game.players[3].lost);
    assert!(matches!(game.stage, mtg_core::GameStage::Play));

    // Seat 1 concedes -> only Seat 0 remains -> game over, Seat 0 wins!
    game.submit(Decision::Concede { seat: 1 })
        .expect("concede seat 1");
    assert!(game.players[1].lost);
    match &game.stage {
        mtg_core::GameStage::Over(go) => {
            assert_eq!(go.winner, Some(0));
        }
        other => panic!("expected GameStage::Over, got {other:?}"),
    }
}

#[test]
fn rule_104_3a_concede_drops_pending_request_for_conceding_player() {
    let mut game = make_game(3, FreeMulligan::Multiplayer, true);
    // Mulligan phase: seat starting_player must decide
    let req = game.advance();
    let seat = req.seat().expect("seat");

    // That seat concedes
    game.submit(Decision::Concede { seat }).expect("concede");
    assert!(game.players[seat].lost);

    // Next request is for the next alive seat
    let req2 = game.advance();
    assert_ne!(req2.seat(), Some(seat));
    assert!(matches!(req2, DecisionRequest::Mulligan { .. }));
}

#[test]
fn test_each_opponent_with_four_players() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;
    game.active_player = 0;
    game.step = Step::PreCombatMain;

    // Put shock_opponents on the stack, controlled by seat 0
    let spell_id = game.gen_group_id();
    let spell_state = ObjectState::new_card("test-opponents-blast", PlayerId(0));
    game.stack
        .push_top(Group::new(spell_id, Qty::ONE, spell_state));

    // Resolve the spell
    game.resolve_top_of_stack();

    // Seat 0 life remains 20; seats 1, 2, 3 took 2 damage -> life is 18
    assert_eq!(game.players[0].life, Qty::from(20));
    assert_eq!(game.players[1].life, Qty::from(18));
    assert_eq!(game.players[2].life, Qty::from(18));
    assert_eq!(game.players[3].life, Qty::from(18));
}

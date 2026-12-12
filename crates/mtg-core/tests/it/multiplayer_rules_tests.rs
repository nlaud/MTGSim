use mtg_core::{
    AttackDeclaration, AttackTarget, CardDef, CardType, ContinuousEffectRecord, Decision,
    DecisionError, DecisionRequest, EffectId, FormatConfig, FreeMulligan, Game, Group, ObjectKind,
    ObjectState, PendingEvent, PlayerId, Qty, SimpleCatalog, Step, ZoneId, check_game_invariants,
    generate_legal_decision,
};
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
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

    catalog.add(CardDef::from_face(
        "test-battle",
        CardFace {
            name: "Test Battle".to_string(),
            card_types: vec![CardType::Battle],
            subtypes: vec!["Siege".to_string()],
            ..Default::default()
        },
    ));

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
        random_seating: false,
    };
    Game::new(
        config,
        mtg_core::SeatDeck::from_mains(vec![deck(); players]),
        42,
        catalog(),
    )
    .expect("new game")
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
            exile_and_draw_cards: None,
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
            exile_and_draw_cards: None,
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
            exile_and_draw_cards: None,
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
            exile_and_draw_cards: None,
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

#[test]
fn rule_800_4a_owned_objects_leave_game() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;
    let bear_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-bear", PlayerId(2)),
        Qty::ONE,
        false,
        bear_id,
    );

    // Seat 2 has cards in hand, library, graveyard, battlefield
    assert!(!game.players[2].hand.groups.is_empty());
    assert!(!game.players[2].library.runs.is_empty());
    assert!(
        game.battlefield
            .groups
            .iter()
            .any(|g| g.state.owner == PlayerId(2))
    );

    // Seat 2 concedes
    game.submit(Decision::Concede { seat: 2 }).expect("concede");

    // All objects owned by Seat 2 have left the game
    assert!(game.players[2].hand.groups.is_empty());
    assert!(game.players[2].library.runs.is_empty());
    assert!(game.players[2].graveyard.runs.is_empty());
    assert!(
        !game
            .battlefield
            .groups
            .iter()
            .any(|g| g.state.owner == PlayerId(2))
    );
    assert!(
        !game
            .exile
            .groups
            .iter()
            .any(|g| g.state.owner == PlayerId(2))
    );
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_800_4a_control_effects_end() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;
    let bear_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-bear", PlayerId(1)),
        Qty::ONE,
        false,
        bear_id,
    );

    // Seat 2 steals Seat 1's bear via continuous effect
    let eff_id = EffectId(100);
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_id,
        timestamp: 1,
        source: bear_id,
        controller: 2,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::ChangeController(2),
        filter: None,
        condition: None,
    });
    if let Some(g) = game.battlefield.find_mut(bear_id) {
        g.state.applied_effects.push(eff_id);
    }
    game.bump_characteristics_generation();

    assert_eq!(
        game.effective_controller(game.battlefield.find(bear_id).unwrap()),
        2
    );

    // Seat 2 concedes -> control effect ends -> control reverts to Seat 1
    game.submit(Decision::Concede { seat: 2 }).expect("concede");

    let bear = game
        .battlefield
        .find(bear_id)
        .expect("bear still on battlefield");
    assert_eq!(game.effective_controller(bear), 1);
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_800_4a_non_card_stack_objects_cease_and_stolen_cards_exiled() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;

    // Bear owned by Seat 1, but default controller is Seat 2 (no continuous effect)
    let bear_id = game.gen_group_id();
    let mut bear_state = ObjectState::new_card("test-bear", PlayerId(1));
    bear_state.controller = PlayerId(2);
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_id);

    // Ability on stack controlled by Seat 2
    let ability_id = game.gen_group_id();
    let mut ability_state = ObjectState::new_token(
        mtg_core::TokenDef::new("Ability", vec![], None, None),
        PlayerId(2),
    );
    ability_state.kind = ObjectKind::Ability(mtg_core::object::AbilityOnStack {
        source_group_id: bear_id,
        source_card_id: None,
        source_snapshot: None,
        ability_index: None,
        ability: None,
        kind: mtg_core::object::AbilityKind::Activated,
        controller: PlayerId(2),
        targets: vec![],
        chosen_modes: vec![],
        x_value: None,
        effects: vec![],
        trigger_context: None,
        granter: None,
        copy_link: None,
    });
    game.stack
        .push_top(Group::new(ability_id, Qty::ONE, ability_state));

    // Card spell on stack owned by Seat 1 but controlled by Seat 2
    let spell_id = game.gen_group_id();
    let mut spell_state = ObjectState::new_card("test-opponents-blast", PlayerId(1));
    spell_state.controller = PlayerId(2);
    game.stack
        .push_top(Group::new(spell_id, Qty::ONE, spell_state));

    // Seat 2 concedes
    game.submit(Decision::Concede { seat: 2 }).expect("concede");

    // Ability ceased to exist
    assert!(game.stack.find(ability_id).is_none());
    assert!(game.exile.find(ability_id).is_none());

    // Card spell on stack was exiled
    assert!(game.stack.find(spell_id).is_none());
    assert!(game.exile.find(spell_id).is_some());

    // Bear on battlefield controlled by Seat 2 was exiled
    assert!(game.battlefield.find(bear_id).is_none());
    assert!(game.exile.find(bear_id).is_some());

    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_800_4b_no_tokens_or_objects_enter_under_leaving_player() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;

    // Seat 2 concedes
    game.submit(Decision::Concede { seat: 2 }).expect("concede");

    // Attempting to create tokens for Seat 2 creates nothing
    game.apply_and_execute_event(PendingEvent::CreateTokens {
        seat: 2,
        definition: mtg_core::TokenDef::new("Token", vec![CardType::Creature], Some(1), Some(1)),
        qty: Qty::from(3),
    });
    assert!(
        !game
            .battlefield
            .groups
            .iter()
            .any(|g| g.state.controller == PlayerId(2))
    );
    check_game_invariants(&game).unwrap();

    // Attempting to put a card onto battlefield under Seat 2's control keeps it in previous zone
    let card_id = game.gen_group_id();
    let mut card_state = ObjectState::new_card("test-bear", PlayerId(2));
    card_state.controller = PlayerId(2);
    let mut grp = Group::new(card_id, Qty::ONE, card_state);
    grp.pinned = true;
    game.players[1].graveyard.push_top(grp);

    game.apply_and_execute_event(PendingEvent::ZoneChange {
        object: card_id,
        from: ZoneId::Graveyard(1),
        to: ZoneId::Battlefield,
        qty: Qty::ONE,
    });
    // Remains in Graveyard
    assert!(game.battlefield.find(card_id).is_none());
    assert!(game.players[1].graveyard.find(card_id).is_some());
}

#[test]
fn rule_800_4c_control_effect_ends_after_default_controller_left_exiles_object() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;
    game.active_player = 0;
    game.step = Step::PostCombatMain;

    // Permanent owned by Seat 3, default controller Seat 1
    let bear_id = game.gen_group_id();
    let mut bear_state = ObjectState::new_card("test-bear", PlayerId(3));
    bear_state.controller = PlayerId(1);
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_id);

    // Seat 0 controls it until end of turn
    let eff_id = EffectId(200);
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_id,
        timestamp: 1,
        source: bear_id,
        controller: 0,
        duration: EffectDuration::UntilEndOfTurn,
        modification: ContinuousModification::ChangeController(0),
        filter: None,
        condition: None,
    });
    if let Some(g) = game.battlefield.find_mut(bear_id) {
        g.state.applied_effects.push(eff_id);
    }
    game.bump_characteristics_generation();
    assert_eq!(
        game.effective_controller(game.battlefield.find(bear_id).unwrap()),
        0
    );

    // Seat 1 leaves the game (default controller leaves)
    game.submit(Decision::Concede { seat: 1 })
        .expect("concede seat 1");

    // Seat 0 still controls it for now
    assert_eq!(
        game.effective_controller(game.battlefield.find(bear_id).unwrap()),
        0
    );

    // Turn proceeds to cleanup
    game.step = Step::Cleanup;
    game.has_discarded_in_cleanup = true;
    game.advance();

    // At cleanup, Seat 0's control effect ended, and default controller (Seat 1) has left -> exiled!
    assert!(game.battlefield.find(bear_id).is_none());
    assert!(game.exile.find(bear_id).is_some());
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_800_4e_combat_damage_not_assigned_and_attackers_removed() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;
    game.active_player = 0;
    game.step = Step::DeclareAttackers;

    let b1 = game.gen_group_id();
    let b2 = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-bear", PlayerId(0)),
        Qty::ONE,
        true,
        b1,
    );
    game.battlefield.insert(
        ObjectState::new_card("test-bear", PlayerId(0)),
        Qty::ONE,
        true,
        b2,
    );

    // Seat 0 attacks Seat 1 with b1, Seat 2 with b2
    game.attacks.push(AttackDeclaration {
        attacker_group: b1,
        qty: Qty::ONE,
        target: AttackTarget::Player(1),
        defender_seat: 1,
    });
    game.attacks.push(AttackDeclaration {
        attacker_group: b2,
        qty: Qty::ONE,
        target: AttackTarget::Player(2),
        defender_seat: 2,
    });
    if let Some(g) = game.battlefield.find_mut(b1) {
        g.state.attacking = Some(AttackTarget::Player(1));
        g.state.tapped = true;
    }
    if let Some(g) = game.battlefield.find_mut(b2) {
        g.state.attacking = Some(AttackTarget::Player(2));
        g.state.tapped = true;
    }

    // Seat 1 concedes
    game.submit(Decision::Concede { seat: 1 })
        .expect("concede seat 1");

    // b1 is removed from combat and remains tapped
    assert_eq!(game.attacks.len(), 1);
    assert_eq!(game.attacks[0].attacker_group, b2);
    let bear1 = game.battlefield.find(b1).unwrap();
    assert_eq!(bear1.state.attacking, None);
    assert!(bear1.state.tapped);

    // Combat damage step
    game.perform_combat_damage(false);

    // Seat 2 took 2 damage (down to 18)
    assert_eq!(game.players[2].life, Qty::from(18));
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_800_4f_unpaid_costs_counter_spell() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;

    let spell_id = game.gen_group_id();
    let spell_state = ObjectState::new_card("test-opponents-blast", PlayerId(1));
    game.stack
        .push_top(Group::new(spell_id, Qty::ONE, spell_state));

    let ward_src = game.gen_group_id();
    game.pending_request = Some(DecisionRequest::PayWard {
        seat: 1,
        spell: spell_id,
        ward_source: ward_src,
        cost: vec![],
        source_name: "Ward Source".to_string(),
        text: "Pay {2} or counter".to_string(),
    });

    // Seat 1 concedes while asked to PayWard
    game.submit(Decision::Concede { seat: 1 })
        .expect("concede seat 1");

    // Spell was countered and is no longer on the stack
    assert!(game.stack.find(spell_id).is_none());
    assert!(
        game.pending_request.is_none() || game.pending_request.as_ref().unwrap().seat() != Some(1)
    );
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_800_4j_active_player_leaves_turn_continues_with_no_active_player() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;
    game.turn_number = 2;
    game.active_player = 0;
    game.step = Step::PreCombatMain;
    game.priority_player = Some(0);

    // Seat 0 (active player) concedes
    game.submit(Decision::Concede { seat: 0 })
        .expect("concede seat 0");
    assert!(game.players[0].lost);

    // Turn continues: priority goes to Seat 1 (next alive)
    let req = game.advance();
    assert_eq!(req.seat(), Some(1));

    // Players pass priority to move to BeginningOfCombat
    assert_eq!(game.priority_player, Some(1));
    game.submit(Decision::PassPriority).unwrap(); // Seat 1 passes
    game.advance();
    game.submit(Decision::PassPriority).unwrap(); // Seat 2 passes
    game.advance();
    game.submit(Decision::PassPriority).unwrap(); // Seat 3 passes
    game.advance();

    // Advance through BeginningOfCombat
    assert_eq!(game.step, Step::BeginningOfCombat);
    game.submit(Decision::PassPriority).unwrap();
    game.advance();
    game.submit(Decision::PassPriority).unwrap();
    game.advance();
    game.submit(Decision::PassPriority).unwrap();
    game.advance();

    // Step should skip DeclareAttackers (rule 800.4j: no declare attackers step occurs) straight to EndOfCombat
    assert_eq!(game.step, Step::EndOfCombat);
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_800_4k_and_800_4m_turn_skipped_and_until_next_turn_expires() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;
    game.turn_number = 2;
    game.active_player = 0;
    game.step = Step::Cleanup;

    // Seat 1 has an UntilYourNextTurn effect
    let eff_id = EffectId(300);
    let eff_src = game.gen_group_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_id,
        timestamp: 1,
        source: eff_src,
        controller: 1,
        duration: EffectDuration::UntilYourNextTurn,
        modification: ContinuousModification::CantAttack,
        filter: None,
        condition: None,
    });

    // Seat 1 concedes during Seat 0's turn
    game.submit(Decision::Concede { seat: 1 })
        .expect("concede seat 1");
    assert!(game.players[1].lost);

    // Advance cleanup of Seat 0: turn transition skips Seat 1 and starts Seat 2
    game.step = Step::Cleanup;
    game.has_discarded_in_cleanup = true;
    game.advance();

    assert_eq!(game.active_player, 2);
    // Rule 800.4m: Seat 1's turn would have begun, so UntilYourNextTurn effect ended!
    assert!(!game.continuous_effects.iter().any(|e| e.id == eff_id));
    check_game_invariants(&game).unwrap();
}

#[test]
fn test_random_bot_four_player_soak_with_conceding_and_invariants() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);

    // Advance through mulligans (all seats keep)
    for _ in 0..4 {
        let req = game.advance();
        assert!(matches!(req, DecisionRequest::Mulligan { .. }));
        game.submit(Decision::Keep).expect("keep");
    }

    // Play loop with decisions and concessions
    let mut rng = mtg_core::Rng::seed_from_u64(12345);
    for step in 0..200 {
        if matches!(game.stage, mtg_core::GameStage::Over(_)) {
            break;
        }

        let req = game.advance();
        if matches!(req, DecisionRequest::GameOver(_)) {
            break;
        }

        // Concede seat 3 at step 20, seat 1 at step 50
        if step == 20 && !game.players[3].lost {
            game.submit(Decision::Concede { seat: 3 })
                .expect("concede 3");
            check_game_invariants(&game).unwrap();
            continue;
        }
        if step == 50 && !game.players[1].lost {
            game.submit(Decision::Concede { seat: 1 })
                .expect("concede 1");
            check_game_invariants(&game).unwrap();
            continue;
        }

        let decision = generate_legal_decision(&game, &mut rng).unwrap_or(Decision::PassPriority);

        let res = game.submit(decision);
        assert!(res.is_ok(), "legal decision failed at step {step}: {res:?}");

        // Invariant check after EVERY decision
        check_game_invariants(&game).unwrap();
    }
}

#[test]
fn rule_800_4d_nothing_owned_by_a_player_who_left_is_created_or_triggers() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    game.stage = mtg_core::GameStage::Play;
    game.active_player = 0;
    game.step = Step::PostCombatMain;
    let source = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-bear", PlayerId(0)),
        Qty::ONE,
        false,
        source,
    );

    // A delayed trigger that would be controlled by seat 2 when it fires.
    game.delayed_triggers.push(mtg_core::DelayedTrigger {
        id: 1,
        source,
        controller: 2,
        ability: mtg_ir::trigger::TriggeredAbility {
            trigger: mtg_ir::trigger::Trigger::Phase {
                step: mtg_ir::trigger::StepPattern::BeginningOfEndStep,
                whose: mtg_ir::trigger::PlayerFilter::Any,
            },
            effects: vec![Effect::GainLife {
                player: PlayerRef::You,
                amount: Value::Fixed(Qty::from(5)),
            }],
            optional: false,
            intervening_if: None,
            limit: None,
        },
        one_shot: true,
        until_end_of_turn: true,
        object: None,
        x_value: None,
        granter: None,
    });

    game.submit(Decision::Concede { seat: 2 }).expect("concede");
    assert!(game.delayed_triggers.is_empty());

    // Nothing owned by seat 2 is created in any zone.
    game.apply_and_execute_event(PendingEvent::CreateTokens {
        seat: 2,
        definition: mtg_core::TokenDef::new("Token", vec![CardType::Creature], Some(1), Some(1)),
        qty: Qty::from(2),
    });
    assert!(
        !game
            .battlefield
            .groups
            .iter()
            .any(|g| g.state.owner == PlayerId(2) || g.state.controller == PlayerId(2))
    );
    assert!(game.stack.runs.is_empty());
    assert!(game.pending_triggers.is_empty());
    assert_eq!(game.players[2].life, Qty::from(20));
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_800_4g_a_choice_owed_by_a_player_who_left_is_not_asked_of_them() {
    // Seat 0 casts a spell that makes each opponent discard one card.
    let mut discard = CardDef::new("test-discard", "Test Discard", vec![CardType::Sorcery]);
    discard
        .face
        .abilities
        .push(Ability::Spell(vec![Effect::Discard {
            count: Value::Fixed(Qty::ONE),
            player: PlayerRef::Each(Filter::Controller(TargetController::Opponent)),
        }]));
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
    catalog.add(discard);
    let mut game = Game::new(
        FormatConfig {
            player_count: 3,
            ..FormatConfig::default()
        },
        mtg_core::SeatDeck::from_mains(vec![deck(); 3]),
        7,
        Arc::new(catalog),
    )
    .expect("new game");
    game.stage = mtg_core::GameStage::Play;
    game.active_player = 0;
    game.step = Step::PreCombatMain;
    game.priority_player = Some(0);
    game.pending_request = None;
    let spell_id = game.gen_group_id();
    game.stack.push_top(Group::new(
        spell_id,
        Qty::ONE,
        ObjectState::new_card("test-discard", PlayerId(0)),
    ));
    game.resolve_top_of_stack();

    // The first opponent in turn order has to choose a card to discard.
    let Some(DecisionRequest::DiscardToHandSize { seat: asked, .. }) = game.pending_request.clone()
    else {
        panic!("expected a discard choice, got {:?}", game.pending_request);
    };
    assert_ne!(asked, 0);

    // That player leaves instead of choosing: nobody else makes the choice for them, because
    // their cards left the game with them.
    game.submit(Decision::Concede { seat: asked })
        .expect("concede");
    let mut rng = mtg_core::rng::Rng::seed_from_u64(1);
    for _ in 0..50 {
        let req = game.advance();
        assert_ne!(req.seat(), Some(asked), "a player who left is never asked");
        if matches!(req, DecisionRequest::Priority { .. }) {
            break;
        }
        let decision = generate_legal_decision(&game, &mut rng).expect("a legal decision");
        game.submit(decision).expect("legal decision");
    }
    assert!(game.players[asked].hand.groups.is_empty());
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_800_4h_a_rule_choice_of_a_player_who_left_goes_to_the_next_player_in_turn_order() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    let req = game.advance();
    let DecisionRequest::Mulligan { seat: first, .. } = req else {
        panic!("expected a mulligan decision, got {req:?}");
    };

    // The seat that has to decide about its opening hand leaves the game.
    game.submit(Decision::Concede { seat: first })
        .expect("concede");
    let next = game.advance();
    let DecisionRequest::Mulligan { seat: second, .. } = next else {
        panic!("expected a mulligan decision, got {next:?}");
    };
    assert_eq!(second, (first + 1) % 4);
}

#[test]
fn rule_800_4i_actions_of_a_player_who_left_can_still_be_found() {
    // Seat 2 draws three cards this turn, then leaves.
    // An effect that asks for the most cards any player drew this turn still counts them.
    let mut catalog = SimpleCatalog::new();
    let mut spell = CardDef::new("test-count", "Test Count", vec![CardType::Instant]);
    spell
        .face
        .abilities
        .push(Ability::Spell(vec![Effect::GainLife {
            player: PlayerRef::You,
            amount: Value::CardsDrawnThisTurn(PlayerRef::Each(Filter::Controller(
                TargetController::You,
            ))),
        }]));
    catalog.add(spell);
    let mut game2 = Game::new(
        FormatConfig {
            player_count: 3,
            ..FormatConfig::default()
        },
        mtg_core::SeatDeck::from_mains(vec![vec!["test-count".to_string(); 40]; 3]),
        9,
        Arc::new(catalog),
    )
    .expect("new game");
    game2.stage = mtg_core::GameStage::Play;
    game2.active_player = 0;
    game2.step = Step::PreCombatMain;
    game2.pending_request = None;
    game2.draw_cards(2, 3);
    game2
        .submit(Decision::Concede { seat: 2 })
        .expect("concede");
    let spell_id = game2.gen_group_id();
    game2.stack.push_top(Group::new(
        spell_id,
        Qty::ONE,
        ObjectState::new_card("test-count", PlayerId(0)),
    ));
    let before = game2.players[0].life.clone();
    game2.resolve_top_of_stack();
    assert_eq!(game2.players[0].life, &before + &Qty::from(3));
}

#[test]
fn rule_800_4j_after_the_active_player_concedes_the_next_turn_has_a_main_phase_with_land_plays() {
    let mut game = make_game(4, FreeMulligan::Multiplayer, true);
    // Everyone keeps, and the starting player reaches their first main phase.
    while matches!(game.advance(), DecisionRequest::Mulligan { .. }) {
        game.submit(Decision::Keep).expect("keep");
    }
    let first = game.active_player;
    loop {
        game.advance();
        if game.step == Step::PreCombatMain && game.priority_player == Some(first) {
            break;
        }
        game.submit(Decision::PassPriority)
            .expect("pass to the first main phase");
    }

    game.submit(Decision::Concede { seat: first })
        .expect("the active player concedes");

    // Everyone still in the game passes until the next player's first main phase.
    let next = (first + 1) % 4;
    for _ in 0..200 {
        let request = game.advance();
        if game.active_player == next
            && game.step == Step::PreCombatMain
            && request.seat() == Some(next)
        {
            let DecisionRequest::Priority { actions, .. } = &request else {
                panic!("expected priority in the main phase, got {request:?}");
            };
            assert!(
                actions
                    .iter()
                    .any(|a| matches!(a, mtg_core::PriorityAction::PlayLand { .. })),
                "the next player can play a land in their main phase: {actions:?}"
            );
            check_game_invariants(&game).unwrap();
            return;
        }
        game.submit(Decision::PassPriority).expect("pass");
    }
    panic!(
        "never reached the next player's main phase: turn {}, active {}, step {:?}",
        game.turn_number, game.active_player, game.step
    );
}

#[test]
fn rule_806_3_a_replay_of_a_randomly_seated_game_keeps_the_seats() {
    // One deck per player, told apart by how many Forests it has.
    let decks: Vec<Vec<String>> = (0..4)
        .map(|seat| {
            let mut deck = vec!["test-forest".to_string(); 20 + seat];
            deck.resize(60, "test-bear".to_string());
            deck
        })
        .collect();
    let config = FormatConfig {
        player_count: 4,
        starting_hand_size: 7,
        random_seating: true,
        ..FormatConfig::default()
    };
    let mut reseated = false;
    for seed in 1..=8 {
        let mut game = Game::new(
            config.clone(),
            mtg_core::SeatDeck::from_mains(decks.clone()),
            seed,
            catalog(),
        )
        .expect("new game");
        game.advance();
        game.submit(Decision::Keep).expect("keep");
        game.advance();
        reseated |= game.decks != decks;

        let again = mtg_core::replay(&game.to_replay_file(), catalog(), None).expect("replay");
        assert_eq!(again.decks, game.decks, "seed {seed}");
        assert_eq!(again.starting_player, game.starting_player, "seed {seed}");
        for (a, b) in again.players.iter().zip(&game.players) {
            assert_eq!(a.hand, b.hand, "seed {seed}");
        }
    }
    assert!(reseated, "no seed changed the order of the players");
}

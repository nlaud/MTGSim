use mtg_core::decision::{Decision, DecisionRequest};
use mtg_core::game::Game;
use mtg_core::object::{GroupId, ObjectState, PlayerId, TargetChoice};
use mtg_core::qty::Qty;
use mtg_core::{CardDef, FormatConfig, Phase, SimpleCatalog, Step};
use mtg_ir::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;
use mtg_ir::target::{TargetFilter, TargetSpec};

fn make_test_game_n(cards: Vec<CardDef>, player_count: usize) -> Game {
    let mut catalog = SimpleCatalog::new();
    for c in cards {
        catalog.add(c);
    }
    let cat_arc = std::sync::Arc::new(catalog);
    let config = FormatConfig {
        player_count,
        starting_life: Qty::from(20),
        starting_hand_size: 0,
        ..FormatConfig::default()
    };
    let decks = vec![vec![]; player_count];
    let mut game =
        Game::new(config, mtg_core::SeatDeck::from_mains(decks), 42, cat_arc).expect("game new");
    game.stage = mtg_core::GameStage::Play;
    game.turn_number = 1;
    game.phase = Phase::PreCombatMain;
    game.step = Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);
    game
}

fn pass_all_priority(game: &mut Game) {
    let count = game.players.len();
    for _ in 0..count {
        game.advance();
        game.submit(Decision::PassPriority).expect("pass priority");
    }
}

#[test]
fn test_gain_control_until_end_of_turn_summoning_sickness() {
    let bear = CardDef::from_face(
        "test-bear",
        CardFace {
            name: "Test Bear".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            ..Default::default()
        },
    );

    let threaten = CardDef::from_face(
        "test-threaten",
        CardFace {
            name: "Test Threaten".to_string(),
            mana_cost: Some(ManaCost {
                red: 1,
                ..Default::default()
            }),
            card_types: vec![CardType::Sorcery],
            abilities: vec![Ability::Spell(vec![Effect::Continuous {
                affected: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                    Filter::HasType(CardType::Creature),
                ))),
                modifications: vec![ContinuousModification::ChangeController(0)],
                duration: EffectDuration::UntilEndOfTurn,
            }])],
            ..Default::default()
        },
    );

    let mut game = make_test_game_n(vec![bear, threaten], 2);

    // Player 1 controls a bear on battlefield (not sick)
    let bear_id = game.gen_group_id();
    let mut bear_state = ObjectState::new_card("test-bear", PlayerId(1));
    bear_state.summoning_sick = false;
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_id);

    // Player 0 has Test Threaten in hand and {R} mana
    let spell_id = game.gen_group_id();
    game.players[0].hand.insert(
        ObjectState::new_card("test-threaten", PlayerId(0)),
        Qty::ONE,
        false,
        spell_id,
    );
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Red, &Qty::ONE);

    // Cast Threaten targeting the bear
    game.advance();
    game.submit(Decision::CastSpell { group_id: spell_id })
        .expect("cast threaten");
    game.submit(Decision::ChooseTargets {
        targets: vec![TargetChoice::Object(bear_id)],
    })
    .expect("choose target bear");

    // Resolve spell
    pass_all_priority(&mut game);

    // Layer 2: Player 0 is now the controller!
    assert_eq!(
        game.effective_controller(game.battlefield.find(bear_id).unwrap()),
        0
    );

    // Rule 302.6: Creature is summoning sick for player 0!
    let bear_group = game.battlefield.find(bear_id).unwrap();
    assert!(bear_group.state.summoning_sick);
    assert!(!game.can_pay_tap_cost(bear_group));

    // End of turn: cleanup step removes UntilEndOfTurn effects and transitions to turn 2
    game.step = Step::Cleanup;
    game.pending_request = None;
    game.advance();

    // Now turn 2 (Player 1's turn), controller reverted back to Player 1 and untapped
    assert_eq!(
        game.effective_controller(game.battlefield.find(bear_id).unwrap()),
        1
    );
    let bear_group2 = game.battlefield.find(bear_id).unwrap();
    assert!(!bear_group2.state.summoning_sick);
}

#[test]
fn test_gain_control_with_haste_can_attack() {
    let bear = CardDef::from_face(
        "test-bear",
        CardFace {
            name: "Test Bear".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            ..Default::default()
        },
    );

    let treason = CardDef::from_face(
        "test-treason",
        CardFace {
            name: "Test Treason".to_string(),
            mana_cost: Some(ManaCost {
                red: 1,
                ..Default::default()
            }),
            card_types: vec![CardType::Sorcery],
            abilities: vec![Ability::Spell(vec![Effect::Continuous {
                affected: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                    Filter::HasType(CardType::Creature),
                ))),
                modifications: vec![
                    ContinuousModification::ChangeController(0),
                    ContinuousModification::AddKeyword(KeywordId::Haste),
                ],
                duration: EffectDuration::UntilEndOfTurn,
            }])],
            ..Default::default()
        },
    );

    let mut game = make_test_game_n(vec![bear, treason], 2);

    let bear_id = game.gen_group_id();
    let mut bear_state = ObjectState::new_card("test-bear", PlayerId(1));
    bear_state.summoning_sick = false;
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_id);

    let spell_id = game.gen_group_id();
    game.players[0].hand.insert(
        ObjectState::new_card("test-treason", PlayerId(0)),
        Qty::ONE,
        false,
        spell_id,
    );
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Red, &Qty::ONE);

    game.advance();
    game.submit(Decision::CastSpell { group_id: spell_id })
        .unwrap();
    game.submit(Decision::ChooseTargets {
        targets: vec![TargetChoice::Object(bear_id)],
    })
    .unwrap();

    pass_all_priority(&mut game);

    // Stolen creature has haste, so it can attack and tap despite being newly controlled!
    let bear_group = game.battlefield.find(bear_id).unwrap();
    assert_eq!(game.effective_controller(bear_group), 0);
    assert!(game.can_pay_tap_cost(bear_group));

    // Advance to DeclareAttackers
    game.step = Step::DeclareAttackers;
    game.pending_request = None;
    match game.advance() {
        DecisionRequest::DeclareAttackers {
            legal_attackers, ..
        } => {
            assert!(legal_attackers.contains(&bear_id));
        }
        ref other => panic!("expected DeclareAttackers, got {:?}", other),
    }
}

#[test]
fn test_permanent_gain_control() {
    let bear = CardDef::from_face(
        "test-bear",
        CardFace {
            name: "Test Bear".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            ..Default::default()
        },
    );

    let control_card = CardDef::from_face(
        "test-control",
        CardFace {
            name: "Test Control".to_string(),
            mana_cost: Some(ManaCost {
                blue: 1,
                ..Default::default()
            }),
            card_types: vec![CardType::Sorcery],
            abilities: vec![Ability::Spell(vec![Effect::Continuous {
                affected: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                    Filter::HasType(CardType::Creature),
                ))),
                modifications: vec![ContinuousModification::ChangeController(0)],
                duration: EffectDuration::Indefinite,
            }])],
            ..Default::default()
        },
    );

    let mut game = make_test_game_n(vec![bear, control_card], 2);

    let bear_id = game.gen_group_id();
    let mut bear_state = ObjectState::new_card("test-bear", PlayerId(1));
    bear_state.summoning_sick = false;
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_id);

    let spell_id = game.gen_group_id();
    game.players[0].hand.insert(
        ObjectState::new_card("test-control", PlayerId(0)),
        Qty::ONE,
        false,
        spell_id,
    );
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Blue, &Qty::ONE);

    game.advance();
    game.submit(Decision::CastSpell { group_id: spell_id })
        .unwrap();
    game.submit(Decision::ChooseTargets {
        targets: vec![TargetChoice::Object(bear_id)],
    })
    .unwrap();

    pass_all_priority(&mut game);

    // Stolen permanently: controller is 0, sick on this turn
    assert_eq!(
        game.effective_controller(game.battlefield.find(bear_id).unwrap()),
        0
    );
    assert!(game.battlefield.find(bear_id).unwrap().state.summoning_sick);

    // Advance through cleanup to next turn: permanent effect does NOT expire
    game.step = Step::Cleanup;
    game.pending_request = None;
    game.advance();
    assert_eq!(
        game.effective_controller(game.battlefield.find(bear_id).unwrap()),
        0
    );

    // Now advance to Player 0's next turn untap:
    game.active_player = 0;
    game.step = Step::Untap;
    game.pending_request = None;
    game.advance();

    // Now controlled since player 0's turn began -> loses summoning sickness!
    assert!(!game.battlefield.find(bear_id).unwrap().state.summoning_sick);
}

#[test]
fn test_equipment_stays_attached_on_control_change_rule_301_5d() {
    let bear = CardDef::from_face(
        "test-bear",
        CardFace {
            name: "Test Bear".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            ..Default::default()
        },
    );

    let sword = CardDef::from_face(
        "test-sword",
        CardFace {
            name: "Test Sword".to_string(),
            card_types: vec![CardType::Artifact],
            subtypes: vec!["Equipment".to_string()],
            ..Default::default()
        },
    );

    let mut game = make_test_game_n(vec![bear, sword], 2);

    // Player 1 controls Bear and Sword, Sword attached to Bear
    let bear_id = game.gen_group_id();
    let bear_state = ObjectState::new_card("test-bear", PlayerId(1));
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_id);

    let sword_id = game.gen_group_id();
    let mut sword_state = ObjectState::new_card("test-sword", PlayerId(1));
    sword_state.attached_to = Some(bear_id);
    game.battlefield
        .insert(sword_state, Qty::ONE, false, sword_id);

    // Change controller of bear to Player 0 via Layer 2 effect
    let eff_id = game.gen_effect_id();
    game.continuous_effects
        .push(mtg_core::continuous::ContinuousEffectRecord {
            id: eff_id,
            timestamp: 10,
            source: GroupId(999),
            controller: 0,
            duration: EffectDuration::UntilEndOfTurn,
            modification: ContinuousModification::ChangeController(0),
            filter: None,
            condition: None,
        });
    game.modify_battlefield_state(bear_id, &Qty::ONE, |s| s.applied_effects.push(eff_id));
    game.bump_characteristics_generation();

    // Bear controller is now 0, Sword controller is 1
    assert_eq!(
        game.effective_controller(game.battlefield.find(bear_id).unwrap()),
        0
    );
    assert_eq!(
        game.effective_controller(game.battlefield.find(sword_id).unwrap()),
        1
    );

    // The creature is still a legal object for the Equipment, so nothing unattaches it
    // (rules 301.5d and 704.5n).
    game.check_state_based_actions();

    let sword_group = game.battlefield.find(sword_id).unwrap();
    assert_eq!(sword_group.state.attached_to, Some(bear_id));
}

#[test]
fn test_for_each_opponent_separate_targets_multiplayer() {
    let bear = CardDef::from_face(
        "test-bear",
        CardFace {
            name: "Test Bear".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            ..Default::default()
        },
    );

    let wipe = CardDef::from_face(
        "test-wipe",
        CardFace {
            name: "Test Wipe".to_string(),
            mana_cost: Some(ManaCost {
                black: 2,
                ..Default::default()
            }),
            card_types: vec![CardType::Sorcery],
            abilities: vec![Ability::Spell(vec![Effect::Destroy {
                target: Affected::Target(TargetSpec::single(TargetFilter::PerOpponent(Box::new(
                    TargetFilter::Permanent(Filter::HasType(CardType::Creature)),
                )))),
            }])],
            ..Default::default()
        },
    );

    // 3-player game: Player 0 (you), Player 1 (opp), Player 2 (opp)
    let mut game = make_test_game_n(vec![bear, wipe], 3);

    // Player 1 controls Bear 1
    let bear1_id = game.gen_group_id();
    let bear1_state = ObjectState::new_card("test-bear", PlayerId(1));
    game.battlefield
        .insert(bear1_state, Qty::ONE, false, bear1_id);

    // Player 2 controls Bear 2
    let bear2_id = game.gen_group_id();
    let bear2_state = ObjectState::new_card("test-bear", PlayerId(2));
    game.battlefield
        .insert(bear2_state, Qty::ONE, false, bear2_id);

    // Player 0 has Test Wipe and mana
    let wipe_id = game.gen_group_id();
    game.players[0].hand.insert(
        ObjectState::new_card("test-wipe", PlayerId(0)),
        Qty::ONE,
        false,
        wipe_id,
    );
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Black, &Qty::from(2));

    // Cast Test Wipe
    game.advance();
    game.submit(Decision::CastSpell { group_id: wipe_id })
        .expect("cast wipe");

    // Engine asks for targets: exactly 2 target slots (one per opponent!)
    match game.pending_request {
        Some(DecisionRequest::ChooseTargets { ref targets, .. }) => {
            assert_eq!(targets.len(), 2);
        }
        ref other => panic!("expected ChooseTargets with 2 slots, got {:?}", other),
    }

    // Choose Bear 1 for opponent 1 and Bear 2 for opponent 2
    game.submit(Decision::ChooseTargets {
        targets: vec![
            TargetChoice::Object(bear1_id),
            TargetChoice::Object(bear2_id),
        ],
    })
    .expect("choose targets");

    // Pass priority across all 3 players to resolve
    pass_all_priority(&mut game);

    // Both chosen creatures controlled by the opponents were destroyed!
    assert!(game.battlefield.find(bear1_id).is_none());
    assert!(game.battlefield.find(bear2_id).is_none());
    assert_eq!(game.players[1].graveyard.runs.len(), 1);
    assert_eq!(game.players[2].graveyard.runs.len(), 1);
}

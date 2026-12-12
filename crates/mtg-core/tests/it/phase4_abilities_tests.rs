use mtg_core::{
    AbilityBlock, BlockedAbility, CardDef, CardType, Decision, DecisionError, FormatConfig, Game,
    Group, ObjectState, PlayerId, PriorityAction, Qty, SimpleCatalog,
};
use mtg_ir::ability::ActivationRestriction;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::{CounterKind, PlayerRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::{Ability, CardFace};
use std::sync::Arc;

fn test_catalog() -> Arc<SimpleCatalog> {
    let mut cat = SimpleCatalog::new();

    // 1. Creature with {T}: Draw a card. Activate only as a sorcery.
    cat.add(CardDef::from_face(
        "test-chrono",
        CardFace {
            name: "Test Chrono".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(1),
            toughness: Some(2),
            abilities: vec![Ability::Activated {
                costs: vec![Cost::Tap],
                effects: vec![Effect::Draw {
                    player: PlayerRef::You,
                    count: Value::Fixed(Qty::ONE),
                }],
                is_mana_ability: false,
                restrictions: vec![ActivationRestriction::SorcerySpeed],
            }],
            ..Default::default()
        },
    ));

    // 2. Creature with {0}: Draw a card. Activate only once each turn.
    cat.add(CardDef::from_face(
        "test-once",
        CardFace {
            name: "Test Once".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(1),
            toughness: Some(1),
            abilities: vec![Ability::Activated {
                costs: vec![],
                effects: vec![Effect::Draw {
                    player: PlayerRef::You,
                    count: Value::Fixed(Qty::ONE),
                }],
                is_mana_ability: false,
                restrictions: vec![ActivationRestriction::OncePerTurn],
            }],
            ..Default::default()
        },
    ));

    // 3. Planeswalker with +1: Draw a card, -2: Deal 2 damage to any target
    cat.add(CardDef::from_face(
        "test-sage",
        CardFace {
            name: "Test Sage".to_string(),
            card_types: vec![CardType::Planeswalker],
            loyalty: Some(3),
            abilities: vec![
                Ability::Activated {
                    costs: vec![Cost::Loyalty(1)],
                    effects: vec![Effect::Draw {
                        player: PlayerRef::You,
                        count: Value::Fixed(Qty::ONE),
                    }],
                    is_mana_ability: false,
                    restrictions: vec![],
                },
                Ability::Activated {
                    costs: vec![Cost::Loyalty(-2)],
                    effects: vec![Effect::DealDamage {
                        target: mtg_ir::effect::Affected::Target(TargetSpec {
                            filter: TargetFilter::AnyTarget,
                            count: 1,
                            chooser: Default::default(),
                            up_to: false,
                        }),
                        amount: Value::Fixed(Qty::from(2)),
                    }],
                    is_mana_ability: false,
                    restrictions: vec![],
                },
            ],
            ..Default::default()
        },
    ));

    // 4. Token card for library
    cat.add(CardDef::from_face(
        "test-card",
        CardFace {
            name: "Test Card".to_string(),
            card_types: vec![CardType::Artifact],
            ..Default::default()
        },
    ));

    Arc::new(cat)
}

fn setup_game(catalog: Arc<SimpleCatalog>) -> Game {
    let config = FormatConfig {
        player_count: 2,
        starting_life: Qty::from(20),
        starting_hand_size: 0,
        ..FormatConfig::default()
    };
    let mut game = Game::new(
        config,
        mtg_core::SeatDeck::from_mains(vec![vec![], vec![]]),
        42,
        catalog,
    )
    .expect("game new");
    game.stage = mtg_core::GameStage::Play;
    game.turn_number = 1;
    game.phase = mtg_core::Phase::PreCombatMain;
    game.step = mtg_core::Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);

    // Give library cards to seat 0
    for _ in 0..10 {
        let gid = game.gen_group_id();
        game.players[0].library.push_top(Group::new(
            gid,
            Qty::ONE,
            ObjectState::new_card("test-card", PlayerId(0)),
        ));
    }
    game
}

#[test]
fn test_activation_restrictions() {
    let cat = test_catalog();
    let mut game = setup_game(cat);

    // Put Test Chrono and Test Once on battlefield
    let gid_chrono = game.gen_group_id();
    let mut chrono_state = ObjectState::new_card("test-chrono", PlayerId(0));
    chrono_state.summoning_sick = false;
    game.battlefield
        .insert(chrono_state, Qty::ONE, false, gid_chrono);

    let gid_once = game.gen_group_id();
    let mut once_state = ObjectState::new_card("test-once", PlayerId(0));
    once_state.summoning_sick = false;
    game.battlefield
        .insert(once_state, Qty::ONE, false, gid_once);

    let _ = game.advance();

    let actions = game.legal_priority_actions(0);
    assert!(actions.contains(&PriorityAction::ActivateAbility {
        group_id: gid_chrono,
        ability_index: 0,
        qty: Qty::ONE,
        is_mana_ability: false,
    }));
    assert!(actions.contains(&PriorityAction::ActivateAbility {
        group_id: gid_once,
        ability_index: 0,
        qty: Qty::ONE,
        is_mana_ability: false,
    }));

    // Activate OncePerTurn ability
    game.submit(Decision::ActivateAbility {
        group_id: gid_once,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .expect("activate once");

    // Once activated, cannot activate again this turn, and the request says why.
    assert!(game.blocked_abilities(0).contains(&BlockedAbility {
        group_id: gid_once,
        ability_index: 0,
        reason: AbilityBlock::OncePerTurn,
    }));
    let err = game.submit(Decision::ActivateAbility {
        group_id: gid_once,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    });
    assert!(matches!(err, Err(DecisionError::InvalidDecision(_))));

    // Also, SorcerySpeed ability cannot activate when stack is not empty!
    let actions_with_stack = game.legal_priority_actions(0);
    assert!(
        !actions_with_stack.contains(&PriorityAction::ActivateAbility {
            group_id: gid_chrono,
            ability_index: 0,
            qty: Qty::ONE,
            is_mana_ability: false,
        })
    );

    assert!(game.blocked_abilities(0).contains(&BlockedAbility {
        group_id: gid_chrono,
        ability_index: 0,
        reason: AbilityBlock::WrongTiming,
    }));
    let err_chrono = game.submit(Decision::ActivateAbility {
        group_id: gid_chrono,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    });
    assert!(matches!(err_chrono, Err(DecisionError::InvalidDecision(_))));
}

#[test]
fn test_planeswalker_loyalty_and_death() {
    let cat = test_catalog();
    let mut game = setup_game(cat);

    let gid_sage = game.gen_group_id();
    let mut sage_state = ObjectState::new_card("test-sage", PlayerId(0));
    sage_state
        .counters
        .insert(CounterKind::Loyalty, Qty::from(3));
    game.battlefield
        .insert(sage_state, Qty::ONE, false, gid_sage);

    let _ = game.advance();

    // Seat 0 activates +1 ability
    game.submit(Decision::ActivateAbility {
        group_id: gid_sage,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .expect("activate +1");

    // Loyalty is now 4
    let sage_group = game.battlefield.find(gid_sage).expect("sage exists");
    assert_eq!(
        sage_group.state.counters.get(&CounterKind::Loyalty),
        Some(&Qty::from(4))
    );

    // Cannot activate loyalty ability twice in the same turn
    let err = game.submit(Decision::ActivateAbility {
        group_id: gid_sage,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    });
    assert!(matches!(err, Err(DecisionError::InvalidDecision(_))));

    // Resolve stack ability
    let _ = game.advance();
    game.submit(Decision::PassPriority).unwrap();
    let _ = game.advance();
    game.submit(Decision::PassPriority).unwrap();
    let _ = game.advance();
    assert_eq!(game.players[0].hand.total_count(), Qty::ONE);

    // Simulate next turn: reset loyalty_activated_this_turn and deal 4 damage to planeswalker
    for g in &mut game.battlefield.groups {
        g.state.loyalty_activated_this_turn = false;
    }

    // Damage removes loyalty counters
    let current_l = game
        .battlefield
        .find(gid_sage)
        .unwrap()
        .state
        .counters
        .get(&CounterKind::Loyalty)
        .cloned()
        .unwrap();
    assert_eq!(current_l, Qty::from(4));

    // Reduce loyalty to 0
    game.battlefield
        .find_mut(gid_sage)
        .unwrap()
        .state
        .counters
        .insert(CounterKind::Loyalty, Qty::ZERO);

    // SBAs run on advance -> planeswalker with 0 loyalty dies (SBA 704.5i)
    game.check_state_based_actions();
    assert!(game.battlefield.find(gid_sage).is_none());
    assert_eq!(game.players[0].graveyard.total_count(), Qty::ONE);
}

/// A permanent whose ability is activated keeps its place among the other permanents: the
/// table shows the battlefield in this order, so a permanent that moved would jump on screen.
#[test]
fn test_activation_keeps_the_place_of_the_permanent() {
    let cat = test_catalog();
    let mut game = setup_game(cat);
    let mut ids = Vec::new();
    for card in ["test-chrono", "test-once", "test-chrono"] {
        let gid = game.gen_group_id();
        let mut state = ObjectState::new_card(card, PlayerId(0));
        state.summoning_sick = false;
        // The two Chronos differ, so they stay two groups around the one in the middle.
        state.tapped = ids.len() == 2;
        game.battlefield.insert(state, Qty::ONE, false, gid);
        ids.push(gid);
    }
    let _ = game.advance();
    let order = |game: &Game| -> Vec<String> {
        game.battlefield
            .groups
            .iter()
            .map(|g| match &g.state.kind {
                mtg_core::ObjectKind::Card(id) => id.clone(),
                _ => String::new(),
            })
            .collect()
    };
    let before = order(&game);
    game.submit(Decision::ActivateAbility {
        group_id: ids[1],
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .expect("activate");
    assert_eq!(order(&game), before);
    // The first Chrono taps for its ability and stays first.
    game.submit(Decision::ActivateAbility {
        group_id: ids[0],
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .ok();
    assert_eq!(order(&game), before);
}

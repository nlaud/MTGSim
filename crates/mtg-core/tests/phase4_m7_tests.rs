use mtg_core::combat::{AttackDeclaration, AttackTarget};
use mtg_core::{
    CardDef, CardType, ContinuousEffectRecord, FormatConfig, Game, ObjectState, PendingEvent,
    Phase, PlayerId, Qty, SimpleCatalog, Step, TargetChoice,
};
use mtg_ir::card_face::CardFace;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::obj_ref::{CounterKind, PlayerRef};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{EventPattern, Trigger};
use mtg_ir::{Ability, StaticAbility, TriggeredAbility};
use std::sync::Arc;

fn make_m7_test_game() -> (Game, Arc<SimpleCatalog>) {
    let mut catalog = SimpleCatalog::new();

    // 1. Bear creature: 2/2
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

    // 2. Aura: Enchant creature, gives enchanted creature +2/+2
    catalog.add(CardDef::from_face(
        "test-aura",
        CardFace {
            name: "Test Aura".to_string(),
            card_types: vec![CardType::Enchantment],
            subtypes: vec!["Aura".to_string()],
            enchant_filter: Some(Filter::HasType(CardType::Creature)),
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::AttachedToSelf,
                modifications: vec![ContinuousModification::ModifyPt {
                    power: 2,
                    toughness: 2,
                }],
                condition: None,
                replacement: None,
            })],
            ..Default::default()
        },
    ));

    // 3. Equipment: Equip {1}, equipped creature gets +1/+1
    catalog.add(CardDef::from_face(
        "test-equipment",
        CardFace {
            name: "Test Equipment".to_string(),
            card_types: vec![CardType::Artifact],
            subtypes: vec!["Equipment".to_string()],
            abilities: vec![
                Ability::Activated {
                    costs: vec![Cost::Mana(mtg_ir::mana::ManaCost {
                        generic: 1,
                        ..Default::default()
                    })],
                    effects: vec![Effect::Attach {
                        target: TargetSpec::single(TargetFilter::Permanent(Filter::And(vec![
                            Filter::Controller(TargetController::You),
                            Filter::HasType(CardType::Creature),
                        ]))),
                    }],
                    is_mana_ability: false,
                    restrictions: vec![],
                },
                Ability::Static(StaticAbility {
                    filter: Filter::AttachedToSelf,
                    modifications: vec![ContinuousModification::ModifyPt {
                        power: 1,
                        toughness: 1,
                    }],
                    condition: None,
                    replacement: None,
                }),
            ],
            ..Default::default()
        },
    ));

    // 4. Vehicle: 4/4 Artifact, Crew 2
    catalog.add(CardDef::from_face(
        "test-vehicle",
        CardFace {
            name: "Test Vehicle".to_string(),
            card_types: vec![CardType::Artifact],
            subtypes: vec!["Vehicle".to_string()],
            power: Some(4),
            toughness: Some(4),
            abilities: vec![Ability::Activated {
                costs: vec![Cost::Crew(2)],
                effects: vec![Effect::Continuous {
                    affected: Affected::Filtered(Filter::SelfRef),
                    modifications: vec![ContinuousModification::AddType(CardType::Creature)],
                    duration: EffectDuration::UntilEndOfTurn,
                }],
                is_mana_ability: false,
                restrictions: vec![],
            }],
            ..Default::default()
        },
    ));

    // 5. Planeswalker with starting loyalty 3
    catalog.add(CardDef::from_face(
        "test-walker",
        CardFace {
            name: "Test Walker".to_string(),
            card_types: vec![CardType::Planeswalker],
            loyalty: Some(3),
            ..Default::default()
        },
    ));

    // 6. Battle with defense 4
    catalog.add(CardDef::from_face(
        "test-battle",
        CardFace {
            name: "Test Battle".to_string(),
            card_types: vec![CardType::Battle],
            subtypes: vec!["Siege".to_string()],
            defense: Some(4),
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Event {
                    event: EventPattern::BattleDefeated {
                        filter: Filter::SelfRef,
                    },
                    one_or_more: false,
                },
                effects: vec![Effect::GainLife {
                    player: PlayerRef::You,
                    amount: mtg_ir::obj_ref::Value::Fixed(Qty::from(5)),
                }],
                optional: false,
                intervening_if: None,
                limit: None,
            })],
            ..Default::default()
        },
    ));

    // 7. Saga with 3 chapters
    catalog.add(CardDef::from_face(
        "test-saga",
        CardFace {
            name: "Test Saga".to_string(),
            card_types: vec![CardType::Enchantment],
            subtypes: vec!["Saga".to_string()],
            abilities: vec![
                Ability::Triggered(TriggeredAbility {
                    trigger: Trigger::Event {
                        event: EventPattern::SagaChapter {
                            saga: Filter::SelfRef,
                            chapter: Some(1),
                        },
                        one_or_more: false,
                    },
                    effects: vec![Effect::GainLife {
                        player: PlayerRef::You,
                        amount: mtg_ir::obj_ref::Value::Fixed(Qty::from(1)),
                    }],
                    optional: false,
                    intervening_if: None,
                    limit: None,
                }),
                Ability::Triggered(TriggeredAbility {
                    trigger: Trigger::Event {
                        event: EventPattern::SagaChapter {
                            saga: Filter::SelfRef,
                            chapter: Some(2),
                        },
                        one_or_more: false,
                    },
                    effects: vec![Effect::GainLife {
                        player: PlayerRef::You,
                        amount: mtg_ir::obj_ref::Value::Fixed(Qty::from(2)),
                    }],
                    optional: false,
                    intervening_if: None,
                    limit: None,
                }),
                Ability::Triggered(TriggeredAbility {
                    trigger: Trigger::Event {
                        event: EventPattern::SagaChapter {
                            saga: Filter::SelfRef,
                            chapter: Some(3),
                        },
                        one_or_more: false,
                    },
                    effects: vec![Effect::GainLife {
                        player: PlayerRef::You,
                        amount: mtg_ir::obj_ref::Value::Fixed(Qty::from(3)),
                    }],
                    optional: false,
                    intervening_if: None,
                    limit: None,
                }),
            ],
            ..Default::default()
        },
    ));

    let cat_arc = Arc::new(catalog);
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
        cat_arc.clone(),
    )
    .expect("game new");
    game.stage = mtg_core::GameStage::Play;
    game.turn_number = 1;
    game.phase = Phase::PreCombatMain;
    game.step = Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);

    (game, cat_arc)
}

#[test]
fn test_aura_attachment_and_sba_cleanup() {
    let (mut game, _) = make_m7_test_game();

    // 1. Put a bear onto the battlefield
    let bear_id = game.gen_group_id();
    let bear_state = ObjectState::new_card("test-bear", PlayerId(0));
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_id);

    // 2. Put aura onto battlefield attached to bear
    let aura_id = game.gen_group_id();
    let mut aura_state = ObjectState::new_card("test-aura", PlayerId(0));
    aura_state.attached_to = Some(bear_id);
    game.battlefield
        .insert(aura_state, Qty::ONE, false, aura_id);

    // Pin bear because it has an attachment
    game.battlefield.pin(bear_id, bear_id);

    // 3. Verify bear gets +2/+2 pump from aura
    let bear_group = game.battlefield.find(bear_id).unwrap().clone();
    let chars = game.compute_characteristics(&bear_group);
    assert_eq!(chars.power, Some(4));
    assert_eq!(chars.toughness, Some(4));

    // 4. Destroy the bear (remove from battlefield)
    game.battlefield.groups.retain(|g| g.id != bear_id);
    assert!(game.battlefield.find(bear_id).is_none());

    // 5. Run SBAs: SBA 704.5m puts unattached Aura into owner's graveyard
    game.check_state_based_actions();
    assert!(game.battlefield.find(aura_id).is_none());
    assert_eq!(game.players[0].graveyard.total_count(), Qty::ONE);
}

#[test]
fn test_equipment_unattaches_on_death_and_stays_on_a_control_change() {
    let (mut game, _) = make_m7_test_game();

    // 1. Put bear and equipment on battlefield
    let bear_id = game.gen_group_id();
    let bear_state = ObjectState::new_card("test-bear", PlayerId(0));
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_id);

    let equip_id = game.gen_group_id();
    let mut equip_state = ObjectState::new_card("test-equipment", PlayerId(0));
    equip_state.attached_to = Some(bear_id);
    game.battlefield
        .insert(equip_state, Qty::ONE, false, equip_id);

    // 2. Verify pumped to 3/3
    let bear_group = game.battlefield.find(bear_id).unwrap().clone();
    let chars = game.compute_characteristics(&bear_group);
    assert_eq!(chars.power, Some(3));
    assert_eq!(chars.toughness, Some(3));

    // 3. Remove bear from battlefield
    game.battlefield.groups.retain(|g| g.id != bear_id);

    // 4. SBA 704.5n: Equipment is unattached, stays on battlefield
    game.check_state_based_actions();
    let equip_group = game.battlefield.find(equip_id).unwrap();
    assert_eq!(equip_group.state.attached_to, None);
    assert_eq!(game.players[0].graveyard.total_count(), Qty::ZERO);

    // 5. Re-attach to a new bear
    let bear2_id = game.gen_group_id();
    let bear2_state = ObjectState::new_card("test-bear", PlayerId(0));
    game.battlefield
        .insert(bear2_state, Qty::ONE, false, bear2_id);

    game.battlefield
        .find_mut(equip_id)
        .unwrap()
        .state
        .attached_to = Some(bear2_id);

    // 6. Change control of bear2 to player 1: the Equipment stays (rule 301.5d)
    game.battlefield
        .find_mut(bear2_id)
        .unwrap()
        .state
        .controller = PlayerId(1);
    game.check_state_based_actions();

    let equip_after = game.battlefield.find(equip_id).unwrap();
    assert_eq!(
        equip_after.state.attached_to,
        Some(bear2_id),
        "Rule 301.5d: the equipped creature's controller need not control the Equipment"
    );
    assert_eq!(equip_after.state.controller, PlayerId(0));
}

#[test]
fn test_vehicle_crew_and_combat() {
    let (mut game, _) = make_m7_test_game();

    // 1. Put Vehicle and Bear on battlefield
    let v_id = game.gen_group_id();
    let v_state = ObjectState::new_card("test-vehicle", PlayerId(0));
    game.battlefield.insert(v_state, Qty::ONE, false, v_id);

    let bear_id = game.gen_group_id();
    let bear_state = ObjectState::new_card("test-bear", PlayerId(0));
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_id);

    // Initial check: vehicle is not a creature
    let v_group = game.battlefield.find(v_id).unwrap().clone();
    let chars = game.compute_characteristics(&v_group);
    assert!(!chars.card_types.contains(&CardType::Creature));

    // 2. Add Layer 4 modification
    let rec = ContinuousEffectRecord {
        id: game.gen_effect_id(),
        timestamp: game.gen_timestamp(),
        source: v_id,
        controller: 0,
        duration: EffectDuration::UntilEndOfTurn,
        modification: ContinuousModification::AddType(CardType::Creature),
        filter: Some(Filter::SelfRef),
        condition: None,
    };
    game.continuous_effects.push(rec);

    // 3. Recompute characteristics of vehicle
    let v_crewed = game.battlefield.find(v_id).unwrap().clone();
    let chars_crewed = game.compute_characteristics(&v_crewed);
    assert!(chars_crewed.card_types.contains(&CardType::Creature));
    assert_eq!(chars_crewed.power, Some(4));
    assert_eq!(chars_crewed.toughness, Some(4));
}

#[test]
fn test_planeswalker_combat_damage_and_death() {
    let (mut game, _) = make_m7_test_game();

    // 1. Put planeswalker on battlefield with 3 loyalty
    let pw_id = game.gen_group_id();
    let mut pw_state = ObjectState::new_card("test-walker", PlayerId(1));
    pw_state.counters.insert(CounterKind::Loyalty, Qty::from(3));
    game.battlefield.insert(pw_state, Qty::ONE, false, pw_id);

    // 2. Bear attacks planeswalker
    let bear_id = game.gen_group_id();
    let bear_state = ObjectState::new_card("test-bear", PlayerId(0));
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_id);

    // Declare attack targeting planeswalker
    game.attacks = vec![AttackDeclaration {
        attacker_group: bear_id,
        qty: Qty::ONE,
        target: AttackTarget::Planeswalker(pw_id),
        defender_seat: 1,
    }];

    // Deal 2 combat damage to planeswalker
    game.perform_combat_damage(false);

    // 3. Loyalty should be 3 - 2 = 1
    let pw_group = game.battlefield.find(pw_id).unwrap();
    assert_eq!(
        pw_group
            .state
            .counters
            .get(&CounterKind::Loyalty)
            .cloned()
            .unwrap_or(Qty::ZERO),
        Qty::ONE
    );

    // 4. Deal another 2 damage to planeswalker
    game.apply_and_execute_event(PendingEvent::Damage {
        source: bear_id,
        target: TargetChoice::Object(pw_id),
        amount: Qty::from(2),
        is_combat: false,
        qty: mtg_core::Qty::ONE,
    });

    // Loyalty is now 0 -> SBA 704.5i puts planeswalker into graveyard
    game.check_state_based_actions();
    assert!(game.battlefield.find(pw_id).is_none());
    assert_eq!(game.players[1].graveyard.total_count(), Qty::ONE);
}

#[test]
fn test_battle_siege_defense_and_defeated() {
    let (mut game, _) = make_m7_test_game();

    // 1. Put Battle on battlefield with 4 defense counters and protector player 1
    let battle_id = game.gen_group_id();
    let mut battle_state = ObjectState::new_card("test-battle", PlayerId(0));
    battle_state
        .counters
        .insert(CounterKind::Defense, Qty::from(4));
    battle_state.protector = Some(1);
    game.battlefield
        .insert(battle_state, Qty::ONE, false, battle_id);

    // 2. Bear attacks battle
    let bear_id = game.gen_group_id();
    let bear_state = ObjectState::new_card("test-bear", PlayerId(0));
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_id);

    game.attacks = vec![AttackDeclaration {
        attacker_group: bear_id,
        qty: Qty::ONE,
        target: AttackTarget::Battle(battle_id),
        defender_seat: 1,
    }];

    // 3. Assign combat damage (2 damage to battle)
    game.perform_combat_damage(false);

    // Defense is now 4 - 2 = 2
    let b_group = game.battlefield.find(battle_id).unwrap();
    assert_eq!(
        b_group
            .state
            .counters
            .get(&CounterKind::Defense)
            .cloned()
            .unwrap_or(Qty::ZERO),
        Qty::from(2)
    );

    // 4. Deal 2 more damage directly
    game.apply_and_execute_event(PendingEvent::Damage {
        source: bear_id,
        target: TargetChoice::Object(battle_id),
        amount: Qty::from(2),
        is_combat: false,
        qty: mtg_core::Qty::ONE,
    });

    // 5. Run SBAs: SBA 704.5v announces BattleDefeated; Siege stays until its trigger leaves the stack
    game.check_state_based_actions();
    assert!(
        game.battlefield.find(battle_id).is_some(),
        "Siege stays until its defeat ability leaves the stack"
    );
    for _ in 0..10 {
        match game.advance() {
            mtg_core::DecisionRequest::Priority { .. } => {
                game.submit(mtg_core::Decision::PassPriority).unwrap();
            }
            // The card's own trigger and the one every Siege has (rule 310.12b).
            mtg_core::DecisionRequest::OrderTriggers { groups, .. } => {
                game.submit(mtg_core::Decision::OrderTriggers {
                    order: (0..groups.len()).collect(),
                })
                .unwrap();
            }
            other => panic!("unexpected request {other:?}"),
        }
        if game.battlefield.find(battle_id).is_none() && game.stack.runs.is_empty() {
            break;
        }
    }
    assert!(game.battlefield.find(battle_id).is_none());
    assert_eq!(game.exile.total_count(), Qty::ONE);
    assert_eq!(game.players[0].life, Qty::from(25));
}

#[test]
fn test_saga_lore_counters_and_chapters_and_sba() {
    let (mut game, _) = make_m7_test_game();

    // 1. Put Saga on battlefield
    let saga_id = game.gen_group_id();
    let mut saga_state = ObjectState::new_card("test-saga", PlayerId(0));
    saga_state.counters.insert(CounterKind::Lore, Qty::ONE);
    game.battlefield
        .insert(saga_state, Qty::ONE, false, saga_id);

    // Verify 1 lore counter
    let saga_g = game.battlefield.find(saga_id).unwrap();
    assert_eq!(
        saga_g
            .state
            .counters
            .get(&CounterKind::Lore)
            .cloned()
            .unwrap_or(Qty::ZERO),
        Qty::ONE
    );

    // 2. Advance saga at beginning of precombat main phase
    game.phase = Phase::PreCombatMain;
    game.step = Step::PreCombatMain;
    game.active_player = 0;
    game.advance_sagas();

    let saga_g2 = game.battlefield.find(saga_id).unwrap();
    assert_eq!(
        saga_g2
            .state
            .counters
            .get(&CounterKind::Lore)
            .cloned()
            .unwrap_or(Qty::ZERO),
        Qty::from(2)
    );

    // 3. Advance again to chapter 3 (max chapter)
    game.advance_sagas();
    let saga_g3 = game.battlefield.find(saga_id).unwrap();
    assert_eq!(
        saga_g3
            .state
            .counters
            .get(&CounterKind::Lore)
            .cloned()
            .unwrap_or(Qty::ZERO),
        Qty::from(3)
    );

    // 4. SBA 714.4: the Saga stays while the chapter III ability has not left the stack
    game.check_state_based_actions();
    assert!(
        game.battlefield.find(saga_id).is_some(),
        "Saga stays until its last chapter ability has resolved"
    );
    for _ in 0..10 {
        match game.advance() {
            mtg_core::DecisionRequest::Priority { .. } => {
                game.submit(mtg_core::Decision::PassPriority).unwrap();
            }
            mtg_core::DecisionRequest::OrderTriggers { groups, .. } => {
                let order = (0..groups.len()).collect();
                game.submit(mtg_core::Decision::OrderTriggers { order })
                    .unwrap();
            }
            other => panic!("unexpected request {other:?}"),
        }
        if game.battlefield.find(saga_id).is_none() {
            break;
        }
    }
    assert!(
        game.battlefield.find(saga_id).is_none(),
        "Saga should be sacrificed by SBA 714.4"
    );
    assert_eq!(game.players[0].graveyard.total_count(), Qty::ONE);
}

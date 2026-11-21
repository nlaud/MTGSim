use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, GroupId, ObjectState,
    PlayerId, Qty, SimpleCatalog, TokenDef,
};
use mtg_ir::effect::Effect;
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{Condition, EventPattern, Trigger, TriggerLimit, TriggeredAbility};
use mtg_ir::{Ability, CardFace};
use std::sync::Arc;

fn setup_game(catalog: Arc<SimpleCatalog>) -> Game {
    let config = FormatConfig {
        player_count: 2,
        starting_life: Qty::from(20),
        starting_hand_size: 0,
        ..FormatConfig::default()
    };
    let mut game = Game::new(config, vec![vec![], vec![]], 42, catalog).expect("game new");
    game.stage = mtg_core::GameStage::Play;
    game.turn_number = 1;
    game.phase = mtg_core::Phase::PreCombatMain;
    game.step = mtg_core::Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);
    game
}

#[test]
fn test_etb_and_dies_triggers() {
    let mut cat = SimpleCatalog::new();

    cat.add(CardDef::from_face(
        "test-phoenix",
        CardFace {
            name: "Test Phoenix".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(1),
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Event {
                    event: EventPattern::Dies {
                        filter: Filter::SelfRef,
                    },
                    one_or_more: false,
                },
                effects: vec![Effect::LoseLife {
                    player: PlayerRef::Each(Filter::Controller(TargetController::Opponent)),
                    amount: Value::Fixed(Qty::from(2)),
                }],
                optional: false,
                intervening_if: None,
                limit: None,
            })],
            ..Default::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));
    let state = ObjectState::new_card("test-phoenix", PlayerId(0));
    let gid = game.gen_group_id();
    game.battlefield.insert(state, Qty::ONE, false, gid);

    if let Some(g) = game.battlefield.find_mut(gid) {
        g.state.marked_damage = 2;
    }

    let _ = game.advance();
    let _ = game.submit(Decision::PassPriority);
    let _ = game.advance();
    let _ = game.submit(Decision::PassPriority);
    let _ = game.advance();

    assert_eq!(game.players[1].life, Qty::from(18));
}

#[test]
fn test_intervening_if_evaluated_at_trigger_and_resolution() {
    let mut cat = SimpleCatalog::new();

    cat.add(CardDef::from_face(
        "test-warden",
        CardFace {
            name: "Test Warden".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Phase {
                    step: mtg_ir::trigger::StepPattern::BeginningOfUpkeep,
                    whose: mtg_ir::trigger::PlayerFilter::You,
                },
                effects: vec![Effect::GainLife {
                    player: PlayerRef::You,
                    amount: Value::Fixed(Qty::from(3)),
                }],
                optional: false,
                intervening_if: Some(Condition::ControlCount {
                    filter: Filter::HasType(CardType::Creature),
                    cmp: mtg_ir::obj_ref::Cmp::GreaterOrEqual,
                    count: Value::Fixed(Qty::from(2)),
                }),
                limit: None,
            })],
            ..Default::default()
        },
    ));

    // Case 1: only 1 creature (Warden) -> does not trigger (intervening if false at trigger)
    let mut game = setup_game(Arc::new(cat));
    let state = ObjectState::new_card("test-warden", PlayerId(0));
    let gid = game.gen_group_id();
    game.battlefield.insert(state, Qty::ONE, false, gid);

    game.step = mtg_core::Step::Upkeep;
    game.check_step_triggers(mtg_core::Step::Upkeep);
    assert_eq!(game.pending_triggers.len(), 0);

    // Case 2: 2 creatures (Warden + Bear) -> triggers
    let gid2 = game.gen_group_id();
    let state2 = ObjectState::new_token(
        TokenDef::new("Bear", vec![CardType::Creature], Some(2), Some(2)),
        PlayerId(0),
    );
    game.battlefield.insert(state2, Qty::ONE, false, gid2);

    game.check_step_triggers(mtg_core::Step::Upkeep);
    assert_eq!(game.pending_triggers.len(), 1);

    // Now process triggers to put on stack
    let _ = game.process_pending_triggers_apnap();
    assert_eq!(game.stack.runs.len(), 1);

    // Before resolution, remove the Bear so count becomes 1 (< 2)
    game.battlefield.groups.retain(|g| g.id != gid2);

    // Pass priority from both players to resolve
    let _ = game.submit(Decision::PassPriority);
    let _ = game.advance();
    let _ = game.submit(Decision::PassPriority);
    let _ = game.advance();

    // Resolving should fizzle because intervening if is false at resolution
    assert_eq!(game.players[0].life, Qty::from(20)); // did not gain life
}

#[test]
fn test_apnap_trigger_ordering() {
    let mut cat = SimpleCatalog::new();

    cat.add(CardDef::from_face(
        "test-t1",
        CardFace {
            name: "Test T1".to_string(),
            card_types: vec![CardType::Creature],
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Event {
                    event: EventPattern::Attacks {
                        filter: Filter::SelfRef,
                        alone: false,
                    },
                    one_or_more: false,
                },
                effects: vec![Effect::GainLife {
                    player: PlayerRef::You,
                    amount: Value::Fixed(Qty::from(1)),
                }],
                optional: false,
                intervening_if: None,
                limit: None,
            })],
            ..Default::default()
        },
    ));

    cat.add(CardDef::from_face(
        "test-t2",
        CardFace {
            name: "Test T2".to_string(),
            card_types: vec![CardType::Creature],
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Event {
                    event: EventPattern::Attacks {
                        filter: Filter::SelfRef,
                        alone: false,
                    },
                    one_or_more: false,
                },
                effects: vec![Effect::GainLife {
                    player: PlayerRef::You,
                    amount: Value::Fixed(Qty::from(2)),
                }],
                optional: false,
                intervening_if: None,
                limit: None,
            })],
            ..Default::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));
    let gid1 = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-t1", PlayerId(0)),
        Qty::ONE,
        false,
        gid1,
    );
    let gid2 = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-t2", PlayerId(0)),
        Qty::ONE,
        false,
        gid2,
    );

    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::Attacks {
            attacker: gid1,
            defender_seat: 1,
        },
        qty: Qty::ONE,
    });
    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::Attacks {
            attacker: gid2,
            defender_seat: 1,
        },
        qty: Qty::ONE,
    });

    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 2);

    let req = game.process_pending_triggers_apnap();
    match req {
        Some(DecisionRequest::OrderTriggers { seat, groups }) => {
            assert_eq!(seat, 0);
            assert_eq!(groups.len(), 2);
            game.submit(Decision::OrderTriggers { order: vec![1, 0] })
                .expect("order triggers");
        }
        _ => panic!("Expected DecisionRequest::OrderTriggers"),
    }

    assert_eq!(game.stack.runs.len(), 2);
}

#[test]
fn test_rule_603_3d_legal_target_check() {
    let pt = mtg_core::PendingTrigger {
        source_group_id: GroupId(1),
        source_card_id: Some("test-spark".to_string()),
        source_snapshot: None,
        ability_index: 0,
        ability: TriggeredAbility {
            trigger: Trigger::Event {
                event: EventPattern::ZoneChange {
                    filter: Filter::SelfRef,
                    from: None,
                    to: Some(mtg_ir::zone::ZoneKind::Battlefield),
                },
                one_or_more: false,
            },
            effects: vec![Effect::DealDamage {
                target: TargetSpec::single(TargetFilter::Permanent(Filter::HasType(
                    CardType::Creature,
                ))),
                amount: Value::Fixed(Qty::from(2)),
            }],
            optional: false,
            intervening_if: None,
            limit: None,
        },
        controller: 0,
        trigger_context: Default::default(),
        qty: Qty::ONE,
    };

    let cat = SimpleCatalog::new();
    let mut game = setup_game(Arc::new(cat));
    // Rule 603.3d: trigger with no legal targets is removed from stack immediately
    game.put_triggered_ability_on_stack(pt);
    assert_eq!(game.stack.runs.len(), 0);
}

#[test]
fn test_rule_605_1b_mana_triggers() {
    let pt = mtg_core::PendingTrigger {
        source_group_id: GroupId(1),
        source_card_id: Some("test-wild".to_string()),
        source_snapshot: None,
        ability_index: 0,
        ability: TriggeredAbility {
            trigger: Trigger::Event {
                event: EventPattern::AbilityActivated {
                    filter: Filter::HasType(CardType::Land),
                    not_mana: false,
                },
                one_or_more: false,
            },
            effects: vec![Effect::AddMana {
                player: PlayerRef::You,
                mana: ManaProduction::Fixed(ManaCost {
                    green: 1,
                    ..Default::default()
                }),
            }],
            optional: false,
            intervening_if: None,
            limit: None,
        },
        controller: 0,
        trigger_context: Default::default(),
        qty: Qty::ONE,
    };

    let cat = SimpleCatalog::new();
    let mut game = setup_game(Arc::new(cat));
    // Rule 605.1b: Mana triggers resolve immediately without using the stack
    game.put_triggered_ability_on_stack(pt);
    assert_eq!(game.stack.runs.len(), 0);
    assert_eq!(game.players[0].mana_pool.green, Qty::ONE);
}

#[test]
fn test_once_each_turn_limit() {
    let mut cat = SimpleCatalog::new();

    cat.add(CardDef::from_face(
        "test-mentor",
        CardFace {
            name: "Test Mentor".to_string(),
            card_types: vec![CardType::Creature],
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Event {
                    event: EventPattern::SpellCast {
                        filter: Filter::HasType(CardType::Creature),
                        caster: mtg_ir::trigger::PlayerFilter::You,
                        order: None,
                    },
                    one_or_more: false,
                },
                effects: vec![Effect::GainLife {
                    player: PlayerRef::You,
                    amount: Value::Fixed(Qty::from(1)),
                }],
                optional: false,
                intervening_if: None,
                limit: Some(TriggerLimit::OnceEachTurn),
            })],
            ..Default::default()
        },
    ));

    cat.add(CardDef::from_face(
        "c1",
        CardFace {
            name: "Creature 1".to_string(),
            card_types: vec![CardType::Creature],
            ..Default::default()
        },
    ));

    cat.add(CardDef::from_face(
        "c2",
        CardFace {
            name: "Creature 2".to_string(),
            card_types: vec![CardType::Creature],
            ..Default::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));
    let gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-mentor", PlayerId(0)),
        Qty::ONE,
        false,
        gid,
    );

    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::SpellCast {
            spell: GroupId(10),
            card_id: Some("c1".to_string()),
            caster: 0,
        },
        qty: Qty::ONE,
    });
    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 1);

    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::SpellCast {
            spell: GroupId(11),
            card_id: Some("c2".to_string()),
            caster: 0,
        },
        qty: Qty::ONE,
    });
    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 1);
}

use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, Group, GroupId, ObjectState,
    PlayerId, Qty, SimpleCatalog, TargetChoice, TokenDef, ZoneId,
};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{Condition, EventPattern, Trigger, TriggerLimit, TriggeredAbility};
use mtg_ir::zone::ZoneKind;
use mtg_ir::{Ability, CardFace};
use std::sync::Arc;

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
                target: mtg_ir::effect::Affected::Target(TargetSpec::single(
                    TargetFilter::Permanent(Filter::HasType(CardType::Creature)),
                )),
                amount: Value::Fixed(Qty::from(2)),
            }],
            optional: false,
            intervening_if: None,
            limit: None,
        },
        controller: 0,
        trigger_context: Default::default(),
        qty: Qty::ONE,
        ordered: false,
        x_value: None,
        granter: None,
        copy_link: None,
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
        ordered: false,
        x_value: None,
        granter: None,
        copy_link: None,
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
                        from_zone: None,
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
            from_zone: None,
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
            from_zone: None,
        },
        qty: Qty::ONE,
    });
    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 1);
}

#[test]
fn test_counted_entering_tokens_1000() {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-soul",
        CardFace {
            name: "Test Essence Soul".to_string(),
            card_types: vec![CardType::Creature],
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Event {
                    event: EventPattern::ZoneChange {
                        filter: Filter::SelfRef,
                        from: None,
                        to: Some(ZoneKind::Battlefield),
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

    let mut game = setup_game(Arc::new(cat));
    let gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-soul", PlayerId(0)),
        Qty::from(1000),
        false,
        gid,
    );

    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::ZoneChange {
            object: gid,
            from: ZoneId::Command,
            to: ZoneId::Battlefield,
        },
        qty: Qty::from(1000),
    });

    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 1);
    assert_eq!(game.pending_triggers[0].qty, Qty::from(1000));

    game.process_pending_triggers_apnap();
    assert_eq!(game.stack.runs.len(), 1);
    assert_eq!(game.stack.runs[0].qty, Qty::from(1000));

    let initial_life = game.players[0].life.clone();
    game.resolve_top_of_stack();
    assert_eq!(game.players[0].life, &initial_life + &Qty::from(1000));
}

#[test]
fn test_counted_dies_pile_500_and_one_or_more() {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-dies-500",
        CardFace {
            name: "Test Dying Pile".to_string(),
            card_types: vec![CardType::Creature],
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Event {
                    event: EventPattern::Dies {
                        filter: Filter::SelfRef,
                    },
                    one_or_more: false,
                },
                effects: vec![Effect::LoseLife {
                    player: PlayerRef::Controller(mtg_ir::obj_ref::ObjRef::Target(0)),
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
        "test-watcher",
        CardFace {
            name: "Test One Or More Watcher".to_string(),
            card_types: vec![CardType::Enchantment],
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Event {
                    event: EventPattern::Dies {
                        filter: Filter::HasType(CardType::Creature),
                    },
                    one_or_more: true,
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

    let mut game = setup_game(Arc::new(cat));
    let watcher_gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-watcher", PlayerId(0)),
        Qty::ONE,
        false,
        watcher_gid,
    );

    let dying_gid = game.gen_group_id();
    let dying_state = ObjectState::new_card("test-dies-500", PlayerId(0));
    // Record LKI
    game.lki.record(dying_gid, dying_state, ZoneId::Battlefield);

    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::Death { object: dying_gid },
        qty: Qty::from(500),
    });

    game.collect_triggers();
    // 2 triggers: one for the 500 dying creatures (qty 500) and one for watcher (qty 1)
    assert_eq!(game.pending_triggers.len(), 2);

    let dying_trig = game
        .pending_triggers
        .iter()
        .find(|pt| pt.source_group_id == dying_gid)
        .expect("dying trigger found");
    assert_eq!(dying_trig.qty, Qty::from(500));

    let watcher_trig = game
        .pending_triggers
        .iter()
        .find(|pt| pt.source_group_id == watcher_gid)
        .expect("watcher trigger found");
    assert_eq!(watcher_trig.qty, Qty::from(1));
}

#[test]
fn test_combat_damage_its_controller_draws() {
    let face = CardFace {
        name: "Test Shared Tactics".to_string(),
        card_types: vec![CardType::Creature],
        abilities: vec![Ability::Triggered(TriggeredAbility {
            trigger: Trigger::Event {
                event: EventPattern::DealsDamage {
                    source: Filter::HasType(CardType::Creature),
                    target: mtg_ir::trigger::DamageTargetFilter::Player(
                        mtg_ir::trigger::PlayerFilter::Opponent,
                    ),
                    combat_only: true,
                },
                one_or_more: false,
            },
            effects: vec![Effect::Draw {
                player: PlayerRef::Controller(mtg_ir::obj_ref::ObjRef::Triggering),
                count: Value::Fixed(Qty::ONE),
            }],
            optional: false,
            intervening_if: None,
            limit: None,
        })],
        ..Default::default()
    };

    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face("tactics", face));
    cat.add(CardDef::from_face(
        "attacker-card",
        CardFace {
            name: "Test Attacker".to_string(),
            card_types: vec![CardType::Creature],
            ..Default::default()
        },
    ));
    cat.add(CardDef::from_face(
        "deck-filler",
        CardFace {
            name: "Test Filler".to_string(),
            card_types: vec![CardType::Land],
            ..Default::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));
    // Give player 1 some cards in library to draw
    for _ in 0..5 {
        let gid = game.gen_group_id();
        game.players[1].library.push_top(Group::new(
            gid,
            Qty::ONE,
            ObjectState::new_card("deck-filler", PlayerId(1)),
        ));
    }

    // Player 0 controls Test Shared Tactics
    let tactics_gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("tactics", PlayerId(0)),
        Qty::ONE,
        false,
        tactics_gid,
    );

    // Player 1 controls an attacker
    let att_gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("attacker-card", PlayerId(1)),
        Qty::ONE,
        false,
        att_gid,
    );

    // Attacker deals combat damage to player 1's opponent (say seat 0 is opponent, or seat 1 attacks seat 0)
    // Wait: player 0 controls tactics, player 1 is an opponent of player 0!
    // So if player 0 attacks player 1 (an opponent of player 0), or if a 3rd party attacks player 1:
    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::CombatDamage(mtg_core::events::CombatDamageEvent {
            source: att_gid,
            target: mtg_core::events::CombatDamageTarget::Player(1), // seat 1 is an opponent of seat 0!
            amount: Qty::from(2),
        }),
        qty: Qty::ONE,
    });

    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 1);
    let pt = game.pending_triggers.remove(0);
    assert_eq!(pt.controller, 0); // Controller of tactics is seat 0

    // Resolve on stack
    game.put_triggered_ability_on_stack(pt);
    assert_eq!(game.stack.runs.len(), 1);

    let p1_hand_before = game.players[1].hand.total_count();
    game.resolve_top_of_stack();
    let p1_hand_after = game.players[1].hand.total_count();

    // Player 1 (its controller) drew a card!
    assert_eq!(p1_hand_after, p1_hand_before + Qty::ONE);
}

#[test]
fn test_second_spell_and_second_draw_counts() {
    let cast_face = CardFace {
        name: "Test Double Caster".to_string(),
        card_types: vec![CardType::Creature],
        abilities: vec![Ability::Triggered(TriggeredAbility {
            trigger: Trigger::Event {
                event: EventPattern::SpellCast {
                    filter: Filter::And(Vec::new()),
                    caster: mtg_ir::trigger::PlayerFilter::You,
                    order: Some(2),
                    from_zone: None,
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
    };

    let draw_face = CardFace {
        name: "Test Second Seeker".to_string(),
        card_types: vec![CardType::Creature],
        abilities: vec![Ability::Triggered(TriggeredAbility {
            trigger: Trigger::Event {
                event: EventPattern::DrawCard {
                    player: mtg_ir::trigger::PlayerFilter::You,
                    order: Some(2),
                },
                one_or_more: false,
            },
            effects: vec![Effect::GainLife {
                player: PlayerRef::You,
                amount: Value::Fixed(Qty::from(3)),
            }],
            optional: false,
            intervening_if: None,
            limit: None,
        })],
        ..Default::default()
    };

    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face("caster", cast_face));
    cat.add(CardDef::from_face("seeker", draw_face));
    cat.add(CardDef::from_face(
        "filler",
        CardFace {
            name: "Test Card".to_string(),
            card_types: vec![CardType::Sorcery],
            ..Default::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));
    let c_gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("caster", PlayerId(0)),
        Qty::ONE,
        false,
        c_gid,
    );
    let s_gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("seeker", PlayerId(0)),
        Qty::ONE,
        false,
        s_gid,
    );

    // 1st spell
    game.players[0].spells_cast_this_turn = 1;
    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::SpellCast {
            spell: GroupId(101),
            card_id: Some("filler".to_string()),
            caster: 0,
            from_zone: None,
        },
        qty: Qty::ONE,
    });
    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 0);

    // 2nd spell
    game.players[0].spells_cast_this_turn = 2;
    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::SpellCast {
            spell: GroupId(102),
            card_id: Some("filler".to_string()),
            caster: 0,
            from_zone: None,
        },
        qty: Qty::ONE,
    });
    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 1);
    game.pending_triggers.clear();

    // 1st draw
    game.players[0].cards_drawn_this_turn = 1;
    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::DrawCard { player: 0 },
        qty: Qty::ONE,
    });
    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 0);

    // 2nd draw
    game.players[0].cards_drawn_this_turn = 2;
    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::DrawCard { player: 0 },
        qty: Qty::ONE,
    });
    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 1);
}

#[test]
fn test_trigger_targeting_player_choice() {
    let cat = SimpleCatalog::new();
    let mut game = setup_game(Arc::new(cat));

    // Put two creatures on the battlefield for seat 0
    let gid1 = game.gen_group_id();
    let state1 = ObjectState::new_token(
        TokenDef::new("Bear 1", vec![CardType::Creature], Some(2), Some(2)),
        PlayerId(0),
    );
    game.battlefield.insert(state1, Qty::ONE, false, gid1);

    let gid2 = game.gen_group_id();
    let state2 = ObjectState::new_token(
        TokenDef::new("Bear 2", vec![CardType::Creature], Some(2), Some(2)),
        PlayerId(0),
    );
    game.battlefield.insert(state2, Qty::ONE, false, gid2);

    let pt = mtg_core::PendingTrigger {
        source_group_id: GroupId(10),
        source_card_id: Some("test-restorer".to_string()),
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
            effects: vec![Effect::Untap {
                target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                    Filter::HasType(CardType::Creature),
                ))),
            }],
            optional: false,
            intervening_if: None,
            limit: None,
        },
        controller: 0,
        trigger_context: Default::default(),
        qty: Qty::ONE,
        ordered: false,
        x_value: None,
        granter: None,
        copy_link: None,
    };
    game.pending_triggers.push(pt);

    // Because there are 2 legal targets, it should request DecisionRequest::ChooseTargets
    let req = game.process_pending_triggers_apnap();
    match req {
        Some(DecisionRequest::ChooseTargets {
            seat,
            targets,
            legal_choices,
            ..
        }) => {
            assert_eq!(seat, 0);
            assert_eq!(targets.len(), 1);
            assert_eq!(legal_choices[0].len(), 2);
            // Submit choice for gid2
            game.submit(Decision::ChooseTargets {
                targets: vec![TargetChoice::Object(gid2)],
            })
            .expect("choose targets");
        }
        other => panic!("expected ChooseTargets request, got {other:?}"),
    }

    assert_eq!(game.stack.runs.len(), 1);
    assert_eq!(
        game.stack.runs[0].state.targets,
        vec![TargetChoice::Object(gid2)]
    );
}

#[test]
fn test_trigger_targeting_autopick_single_choice() {
    let cat = SimpleCatalog::new();
    let mut game = setup_game(Arc::new(cat));

    // Exactly one creature on battlefield
    let gid1 = game.gen_group_id();
    let state1 = ObjectState::new_token(
        TokenDef::new("Bear 1", vec![CardType::Creature], Some(2), Some(2)),
        PlayerId(0),
    );
    game.battlefield.insert(state1, Qty::ONE, false, gid1);

    let pt = mtg_core::PendingTrigger {
        source_group_id: GroupId(10),
        source_card_id: Some("test-restorer".to_string()),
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
            effects: vec![Effect::Untap {
                target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                    Filter::HasType(CardType::Creature),
                ))),
            }],
            optional: false,
            intervening_if: None,
            limit: None,
        },
        controller: 0,
        trigger_context: Default::default(),
        qty: Qty::ONE,
        ordered: false,
        x_value: None,
        granter: None,
        copy_link: None,
    };
    game.pending_triggers.push(pt);

    // Because there is exactly 1 legal choice and not optional, it should auto-pick and put on stack!
    let req = game.process_pending_triggers_apnap();
    assert!(req.is_none());
    assert_eq!(game.stack.runs.len(), 1);
    assert_eq!(
        game.stack.runs[0].state.targets,
        vec![TargetChoice::Object(gid1)]
    );
}

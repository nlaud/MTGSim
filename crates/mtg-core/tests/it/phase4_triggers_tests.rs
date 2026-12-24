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
                functions_in: None,
            })],
            ..Default::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));
    let state = ObjectState::new_card("test-phoenix", PlayerId(0));
    let gid = game.gen_group_id();
    game.battlefield
        .insert(state, Qty::ONE, mtg_core::PilePin::Unpinned, gid);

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
                functions_in: None,
            })],
            ..Default::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));
    let state = ObjectState::new_card("test-warden", PlayerId(0));
    let gid = game.gen_group_id();
    game.battlefield
        .insert(state, Qty::ONE, mtg_core::PilePin::Unpinned, gid);

    game.step = mtg_core::Step::Upkeep;
    game.check_step_triggers(mtg_core::Step::Upkeep);
    assert_eq!(game.pending_triggers.len(), 0);

    let gid2 = game.gen_group_id();
    let state2 = ObjectState::new_token(
        TokenDef::new("Bear", vec![CardType::Creature], Some(2), Some(2)),
        PlayerId(0),
    );
    game.battlefield
        .insert(state2, Qty::ONE, mtg_core::PilePin::Unpinned, gid2);

    game.check_step_triggers(mtg_core::Step::Upkeep);
    assert_eq!(game.pending_triggers.len(), 1);

    let _ = game.process_pending_triggers_apnap();
    assert_eq!(game.stack.len(), 1);

    game.battlefield.groups.retain(|g| g.id != gid2);

    let _ = game.submit(Decision::PassPriority);
    let _ = game.advance();
    let _ = game.submit(Decision::PassPriority);
    let _ = game.advance();

    assert_eq!(game.players[0].life, Qty::from(20));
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
                functions_in: None,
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
                functions_in: None,
            })],
            ..Default::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));
    let gid1 = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-t1", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        gid1,
    );
    let gid2 = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-t2", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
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

    assert_eq!(game.stack.len(), 2);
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
            functions_in: None,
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
    game.put_triggered_ability_on_stack(pt);
    assert_eq!(game.stack.len(), 0);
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
                event: EventPattern::TappedForMana {
                    filter: Filter::HasType(CardType::Land),
                    player: mtg_ir::trigger::PlayerFilter::You,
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
            functions_in: None,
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
    game.put_triggered_ability_on_stack(pt);
    assert_eq!(game.stack.len(), 0);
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
                functions_in: None,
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
        mtg_core::PilePin::Unpinned,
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
                functions_in: None,
            })],
            ..Default::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));
    let gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-soul", PlayerId(0)),
        Qty::from(1000),
        mtg_core::PilePin::Unpinned,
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
    assert_eq!(game.stack.len(), 1);
    assert_eq!(game.stack.top().unwrap().qty, Qty::from(1000));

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
                functions_in: None,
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
                functions_in: None,
            })],
            ..Default::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));
    let watcher_gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-watcher", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        watcher_gid,
    );

    let dying_gid = game.gen_group_id();
    let dying_state = ObjectState::new_card("test-dies-500", PlayerId(0));
    game.lki.record(dying_gid, dying_state, ZoneId::Battlefield);

    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::Death { object: dying_gid },
        qty: Qty::from(500),
    });

    game.collect_triggers();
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
        card_types: vec![CardType::Enchantment],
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
            functions_in: None,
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
            power: Some(2),
            toughness: Some(2),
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

    let config = FormatConfig {
        player_count: 3,
        starting_life: Qty::from(20),
        starting_hand_size: 0,
        ..FormatConfig::default()
    };
    let mut game = Game::new(
        config,
        mtg_core::SeatDeck::from_mains(vec![vec![], vec![], vec![]]),
        42,
        Arc::new(cat),
    )
    .expect("game new");
    game.stage = mtg_core::GameStage::Play;
    game.turn_number = 1;
    game.active_player = 2;
    game.phase = mtg_core::Phase::Combat;
    game.step = mtg_core::Step::DeclareAttackers;
    game.priority_player = None;
    for _ in 0..5 {
        let gid = game.gen_group_id();
        game.players[2].library.push_top(Group::new(
            gid,
            Qty::ONE,
            ObjectState::new_card("deck-filler", PlayerId(2)),
        ));
    }

    let tactics_gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("tactics", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        tactics_gid,
    );

    let attacker_gid = game.gen_group_id();
    let mut attacker = ObjectState::new_card("attacker-card", PlayerId(2));
    attacker.summoning_sick = false;
    game.battlefield.insert(
        attacker,
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        attacker_gid,
    );

    let DecisionRequest::DeclareAttackers { .. } = game.advance() else {
        panic!("expected Seat 3 to declare attackers");
    };
    game.submit(Decision::DeclareAttackers {
        attacks: vec![(attacker_gid, Qty::ONE, mtg_core::AttackTarget::Player(1))],
        bands: Vec::new(),
    })
    .expect("Seat 3 attacks Seat 2");

    let tactics_hand = game.players[0].hand.total_count();
    let attacker_hand = game.players[2].hand.total_count();
    for _ in 0..40 {
        if game.step == mtg_core::Step::EndOfCombat {
            break;
        }
        match game.advance() {
            DecisionRequest::Priority { .. } => {
                game.submit(Decision::PassPriority).expect("pass");
            }
            DecisionRequest::DeclareBlockers { .. } => {
                game.submit(Decision::DeclareBlockers { blocks: Vec::new() })
                    .expect("no blockers");
            }
            other => panic!("unexpected request {other:?}"),
        }
    }

    assert_eq!(game.players[1].life, Qty::from(18));
    assert_eq!(game.players[2].hand.total_count(), attacker_hand + Qty::ONE);
    assert_eq!(game.players[0].hand.total_count(), tactics_hand);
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
            functions_in: None,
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
            functions_in: None,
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
        mtg_core::PilePin::Unpinned,
        c_gid,
    );
    let s_gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("seeker", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        s_gid,
    );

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

    game.players[0].cards_drawn_this_turn = 1;
    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::DrawCard { player: 0 },
        qty: Qty::ONE,
    });
    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 0);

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

    let gid1 = game.gen_group_id();
    let state1 = ObjectState::new_token(
        TokenDef::new("Bear 1", vec![CardType::Creature], Some(2), Some(2)),
        PlayerId(0),
    );
    game.battlefield
        .insert(state1, Qty::ONE, mtg_core::PilePin::Unpinned, gid1);

    let gid2 = game.gen_group_id();
    let state2 = ObjectState::new_token(
        TokenDef::new("Bear 2", vec![CardType::Creature], Some(2), Some(2)),
        PlayerId(0),
    );
    game.battlefield
        .insert(state2, Qty::ONE, mtg_core::PilePin::Unpinned, gid2);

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
            functions_in: None,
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
            game.submit(Decision::ChooseTargets {
                targets: vec![TargetChoice::Object(gid2)],
            })
            .expect("choose targets");
        }
        other => panic!("expected ChooseTargets request, got {other:?}"),
    }

    assert_eq!(game.stack.len(), 1);
    assert_eq!(
        game.stack.top().unwrap().state.targets,
        vec![TargetChoice::Object(gid2)]
    );
}

#[test]
fn test_trigger_targeting_autopick_single_choice() {
    let cat = SimpleCatalog::new();
    let mut game = setup_game(Arc::new(cat));

    let gid1 = game.gen_group_id();
    let state1 = ObjectState::new_token(
        TokenDef::new("Bear 1", vec![CardType::Creature], Some(2), Some(2)),
        PlayerId(0),
    );
    game.battlefield
        .insert(state1, Qty::ONE, mtg_core::PilePin::Unpinned, gid1);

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
            functions_in: None,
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

    let req = game.process_pending_triggers_apnap();
    assert!(req.is_none());
    assert_eq!(game.stack.len(), 1);
    assert_eq!(
        game.stack.top().unwrap().state.targets,
        vec![TargetChoice::Object(gid1)]
    );
}

#[test]
fn test_other_of_pile_with_chosen_color_trigger() {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-chosen-kin",
        CardFace {
            name: "Test Chosen Kin".to_string(),
            card_types: vec![CardType::Creature],
            mana_cost: Some(ManaCost {
                red: 1,
                ..Default::default()
            }),
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Event {
                    event: EventPattern::ZoneChange {
                        filter: Filter::And(vec![
                            Filter::Not(Box::new(Filter::SelfRef)),
                            Filter::HasType(CardType::Creature),
                            Filter::ChosenColor,
                        ]),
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
                functions_in: None,
            })],
            ..Default::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));
    let gid = game.gen_group_id();
    let mut state = ObjectState::new_card("test-chosen-kin", PlayerId(0));
    state.chosen = Some(mtg_ir::ChosenValue::Color {
        color: mtg_ir::Color::Red,
    });
    game.battlefield
        .insert(state, Qty::from(3), mtg_core::PilePin::Unpinned, gid);

    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::ZoneChange {
            object: gid,
            from: ZoneId::Command,
            to: ZoneId::Battlefield,
        },
        qty: Qty::from(3),
    });

    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 1);
    assert_eq!(game.pending_triggers[0].qty, Qty::from(6));
}

#[test]
fn test_granted_triggered_ability_beyond_64_copies() {
    let mut cat = SimpleCatalog::new();
    let granted_trigger = Ability::Triggered(TriggeredAbility {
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
        functions_in: None,
    });
    cat.add(CardDef::from_face(
        "test-granter-pile",
        CardFace {
            name: "Test Granter".to_string(),
            card_types: vec![CardType::Creature],
            abilities: vec![Ability::Static(mtg_ir::ability::StaticAbility {
                filter: Filter::And(vec![
                    Filter::Controller(TargetController::You),
                    Filter::HasType(CardType::Creature),
                    Filter::Not(Box::new(Filter::SelfRef)),
                ]),
                modifications: vec![mtg_ir::continuous::ContinuousModification::AddAbility(
                    Box::new(granted_trigger),
                )],
                condition: None,
                replacement: None,
            })],
            ..Default::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-attacker",
        CardFace {
            name: "Test Attacker".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(1),
            toughness: Some(1),
            ..Default::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));
    let granter_gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-granter-pile", PlayerId(0)),
        Qty::from(100),
        mtg_core::PilePin::Unpinned,
        granter_gid,
    );
    let attacker_gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-attacker", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        attacker_gid,
    );

    let attacker_group = game.battlefield.find(attacker_gid).unwrap();
    let chars = game.compute_characteristics(attacker_group);
    assert_eq!(chars.abilities.len(), 1);
    assert_eq!(chars.abilities[0].copies, 100);

    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::Attacks {
            attacker: attacker_gid,
            defender_seat: 1,
        },
        qty: Qty::ONE,
    });

    game.collect_triggers();
    assert_eq!(game.pending_triggers.len(), 1);
    assert_eq!(game.pending_triggers[0].qty, Qty::from(100));
}

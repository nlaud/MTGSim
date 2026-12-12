use mtg_core::replacement::{PendingEvent, ReplacementEffectRecord};
use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, Group, GroupId, ObjectKind,
    ObjectState, PlayerId, Qty, SimpleCatalog, TokenDef,
};
use mtg_ir::continuous::EffectDuration;
use mtg_ir::effect::Effect;
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::obj_ref::{CounterKind, PlayerRef, Value};
use mtg_ir::replacement::{
    DamageModification, DrawReplacementAction, LifeGainModification, ReplacementEffect,
    ReplacementKind,
};
use mtg_ir::trigger::{
    DamageTargetFilter, EventPattern, PlayerFilter, StepPattern, Trigger, TriggeredAbility,
};
use mtg_ir::zone::ZoneKind;
use mtg_ir::{Ability, CardFace, StaticAbility};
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
fn test_enters_tapped_replacement() {
    let mut cat = SimpleCatalog::new();

    // Self enters tapped
    cat.add(CardDef::from_face(
        "test-tapped-stone",
        CardFace {
            name: "Test Tapped Stone".to_string(),
            card_types: vec![CardType::Artifact],
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::SelfRef,
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffect {
                    is_self: true,
                    condition: None,
                    kind: ReplacementKind::EntersTapped { filter: None },
                }),
            })],
            ..CardFace::default()
        },
    ));

    // Opponent creatures enter tapped
    cat.add(CardDef::from_face(
        "test-suppressor-orb",
        CardFace {
            name: "Test Suppressor Orb".to_string(),
            card_types: vec![CardType::Artifact],
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::SelfRef,
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffect {
                    is_self: false,
                    condition: None,
                    kind: ReplacementKind::EntersTapped {
                        filter: Some(Filter::And(vec![
                            Filter::HasType(CardType::Creature),
                            Filter::Controller(TargetController::Opponent),
                        ])),
                    },
                }),
            })],
            ..CardFace::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));

    // 1. Cast self-tapped permanent
    let gid1 = game.gen_group_id();
    let state1 = ObjectState::new_card("test-tapped-stone".to_string(), PlayerId(0));
    let act_id1 = game.battlefield.insert(state1, Qty::ONE, false, gid1);
    game.apply_enters_battlefield_replacements(act_id1, 0);

    let g1 = game.battlefield.find(act_id1).expect("find stone");
    assert!(
        g1.state.tapped,
        "Self-enters-tapped permanent should be tapped"
    );

    // 2. Put suppressor orb under seat 0's control
    let orb_gid = game.gen_group_id();
    let orb_state = ObjectState::new_card("test-suppressor-orb".to_string(), PlayerId(0));
    game.battlefield.insert(orb_state, Qty::ONE, false, orb_gid);
    game.bump_characteristics_generation();

    // 3. Seat 1 creates a creature token
    let tok_def = TokenDef {
        name: "Test Goblin".to_string(),
        power: Some(1),
        toughness: Some(1),
        colors: vec![],
        subtypes: vec!["Goblin".to_string()],
        card_types: vec![CardType::Creature],
        supertypes: vec![],
        keywords: vec![],
        abilities: vec![],
        mana_cost: None,
        enchant: None,
        source: None,
        copy_art: None,
        back: None,
        room: None,
        interchangeable_key: None,
        granter: None,
    };
    game.apply_and_execute_event(PendingEvent::CreateTokens {
        seat: 1,
        definition: tok_def.clone(),
        qty: Qty::ONE,
    });

    let opp_creature = game
        .battlefield
        .groups
        .iter()
        .find(|g| g.state.controller == PlayerId(1))
        .expect("find opp creature");
    assert!(
        opp_creature.state.tapped,
        "Opponent creature should enter tapped due to suppressor orb"
    );

    // 4. Seat 0 creates a creature token (should enter untapped)
    game.apply_and_execute_event(PendingEvent::CreateTokens {
        seat: 0,
        definition: tok_def.clone(),
        qty: Qty::ONE,
    });
    let own_creature = game
        .battlefield
        .groups
        .iter()
        .find(|g| {
            g.state.controller == PlayerId(0) && g.state.kind == ObjectKind::Token(tok_def.clone())
        })
        .expect("find own creature");
    assert!(
        !own_creature.state.tapped,
        "Own creature should enter untapped"
    );
}

#[test]
fn test_enters_with_counters_replacement() {
    let mut cat = SimpleCatalog::new();

    cat.add(CardDef::from_face(
        "test-sprout-golem",
        CardFace {
            name: "Test Sprout Golem".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(0),
            toughness: Some(0),
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::SelfRef,
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffect {
                    is_self: true,
                    condition: None,
                    kind: ReplacementKind::EntersWithCounters {
                        filter: None,
                        counter: CounterKind::P1P1,
                        count: Value::Fixed(Qty::from(3)),
                    },
                }),
            })],
            ..CardFace::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));

    let gid = game.gen_group_id();
    let state = ObjectState::new_card("test-sprout-golem".to_string(), PlayerId(0));
    let act_id = game.battlefield.insert(state, Qty::ONE, false, gid);
    game.apply_enters_battlefield_replacements(act_id, 0);

    let g = game.battlefield.find(act_id).expect("find golem");
    let counters = g
        .state
        .counters
        .get(&CounterKind::P1P1)
        .cloned()
        .unwrap_or(Qty::ZERO);
    assert_eq!(counters, Qty::from(3));
}

#[test]
fn test_dies_to_exile_replacement_prevents_death_triggers() {
    let mut cat = SimpleCatalog::new();

    // Creature with both a dies trigger and "if this would die, exile it instead"
    cat.add(CardDef::from_face(
        "test-phoenix-spark",
        CardFace {
            name: "Test Phoenix Spark".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(1),
            abilities: vec![
                Ability::Triggered(TriggeredAbility {
                    trigger: Trigger::Event {
                        event: EventPattern::Dies {
                            filter: Filter::SelfRef,
                        },
                        one_or_more: false,
                    },
                    effects: vec![Effect::GainLife {
                        player: PlayerRef::You,
                        amount: Value::Fixed(Qty::from(5)),
                    }],
                    optional: false,
                    intervening_if: None,
                    limit: None,
                }),
                Ability::Static(StaticAbility {
                    filter: Filter::SelfRef,
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffect {
                        is_self: true,
                        condition: None,
                        kind: ReplacementKind::ZoneChange {
                            filter: None,
                            from: Some(ZoneKind::Battlefield),
                            to: ZoneKind::Graveyard,
                            replacement_to: ZoneKind::Exile,
                            delayed: None,
                        },
                    }),
                }),
            ],
            ..CardFace::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));

    let gid = game.gen_group_id();
    let state = ObjectState::new_card("test-phoenix-spark".to_string(), PlayerId(0));
    let act_id = game.battlefield.insert(state, Qty::ONE, false, gid);
    game.bump_characteristics_generation();

    // Mark lethal damage on the creature and run SBAs
    game.modify_battlefield_state(act_id, &Qty::ONE, |s| {
        s.marked_damage = 2;
    });
    game.check_state_based_actions();

    // Verify: creature is in Exile, not Graveyard
    assert!(
        game.exile
            .groups
            .iter()
            .any(|g| g.state.kind == ObjectKind::Card("test-phoenix-spark".to_string())),
        "Creature should be in exile"
    );
    assert!(
        game.players[0].graveyard.runs.is_empty(),
        "Graveyard should be empty"
    );

    // Dies trigger must not fire when replacement exiles the creature
    assert!(
        game.pending_triggers.is_empty(),
        "Dies trigger must not fire when replacement exiles the creature"
    );
    assert_eq!(game.players[0].life, Qty::from(20));
}

#[test]
fn test_rest_in_peace_style_zone_change_replacement() {
    let mut cat = SimpleCatalog::new();

    cat.add(CardDef::from_face(
        "test-hallowed-void",
        CardFace {
            name: "Test Hallowed Void".to_string(),
            card_types: vec![CardType::Enchantment],
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::SelfRef,
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffect {
                    is_self: false,
                    condition: None,
                    kind: ReplacementKind::ZoneChange {
                        filter: None,
                        from: None,
                        to: ZoneKind::Graveyard,
                        replacement_to: ZoneKind::Exile,
                        delayed: None,
                    },
                }),
            })],
            ..CardFace::default()
        },
    ));

    cat.add(CardDef::from_face(
        "test-bear",
        CardFace {
            name: "Test Bear".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            ..CardFace::default()
        },
    ));

    let mut game = setup_game(Arc::new(cat));

    // Place void on battlefield
    let void_gid = game.gen_group_id();
    let void_state = ObjectState::new_card("test-hallowed-void".to_string(), PlayerId(0));
    game.battlefield
        .insert(void_state, Qty::ONE, false, void_gid);

    // Place creature on battlefield
    let bear_gid = game.gen_group_id();
    let bear_state = ObjectState::new_card("test-bear".to_string(), PlayerId(1));
    let act_bear_gid = game
        .battlefield
        .insert(bear_state, Qty::ONE, false, bear_gid);
    game.bump_characteristics_generation();

    // Destroy creature via SBA lethal damage
    game.modify_battlefield_state(act_bear_gid, &Qty::ONE, |s| {
        s.marked_damage = 2;
    });
    game.check_state_based_actions();

    assert!(
        game.exile
            .groups
            .iter()
            .any(|g| g.state.kind == ObjectKind::Card("test-bear".to_string())),
        "Bear should be in exile"
    );
    assert!(
        game.players[1].graveyard.runs.is_empty(),
        "Player 1 graveyard should be empty"
    );
}

#[test]
fn test_draw_replacement_skip_and_exile() {
    let cat = Arc::new(SimpleCatalog::new());
    let mut game = setup_game(cat);

    // 1. Skip draw replacement
    let rep_id = game.gen_replacement_id();
    game.add_replacement_effect(ReplacementEffectRecord {
        id: rep_id,
        source: GroupId(1),
        source_name: "Test Solitary Vault".to_string(),
        controller: 0,
        effect: ReplacementEffect {
            is_self: false,
            condition: None,
            kind: ReplacementKind::Draw {
                player: PlayerFilter::You,
                step: Some(StepPattern::BeginningOfDraw),
                action: DrawReplacementAction::Skip,
            },
        },
        duration: EffectDuration::WhileSourceOnBattlefield,
        remaining_shield: None,
    });

    // Empty library
    game.players[0].library.runs.clear();

    // Draw in draw step -> should skip, player does NOT lose!
    game.step = mtg_core::Step::Draw;
    game.draw_cards(0, 1);
    assert!(!game.players[0].lost);
    assert!(!game.players[0].drew_from_empty);

    // 2. Exile top card replacement
    let rep_id2 = game.gen_replacement_id();
    game.add_replacement_effect(ReplacementEffectRecord {
        id: rep_id2,
        source: GroupId(2),
        source_name: "Test Sifter".to_string(),
        controller: 0,
        effect: ReplacementEffect {
            is_self: false,
            condition: None,
            kind: ReplacementKind::Draw {
                player: PlayerFilter::You,
                step: None,
                action: DrawReplacementAction::ExileTopCard,
            },
        },
        duration: EffectDuration::WhileSourceOnBattlefield,
        remaining_shield: None,
    });

    // Add 2 cards to library
    let gid_lib = game.gen_group_id();
    let lib_card = ObjectState::new_card("test-card".to_string(), PlayerId(0));
    game.players[0]
        .library
        .push_top(Group::new(gid_lib, Qty::from(2), lib_card));

    game.step = mtg_core::Step::PreCombatMain;
    game.draw_cards(0, 2);

    assert_eq!(game.players[0].hand.total_count(), Qty::ZERO);
    assert_eq!(game.exile.total_count(), Qty::from(2));
}

#[test]
fn test_damage_doubling_replacement() {
    let cat = Arc::new(SimpleCatalog::new());
    let mut game = setup_game(cat);

    let gid = game.gen_group_id();
    let state = ObjectState::new_token(
        TokenDef {
            name: "Test Ogre".to_string(),
            power: Some(3),
            toughness: Some(5),
            colors: vec![],
            subtypes: vec![],
            card_types: vec![CardType::Creature],
            supertypes: vec![],
            keywords: vec![],
            abilities: vec![],
            mana_cost: None,
            enchant: None,
            source: None,
            copy_art: None,
            back: None,
            room: None,
            interchangeable_key: None,
            granter: None,
        },
        PlayerId(0),
    );
    let act_id = game.battlefield.insert(state, Qty::ONE, false, gid);

    let rep_id = game.gen_replacement_id();
    game.add_replacement_effect(ReplacementEffectRecord {
        id: rep_id,
        source: act_id,
        source_name: "Test Vulnerable Aura".to_string(),
        controller: 0,
        effect: ReplacementEffect {
            is_self: true,
            condition: None,
            kind: ReplacementKind::Damage {
                source_filter: None,
                target_filter: None,
                is_combat: None,
                modification: DamageModification::Double,
            },
        },
        duration: EffectDuration::WhileSourceOnBattlefield,
        remaining_shield: None,
    });

    // Deal 2 damage to ogre -> should become 4
    game.apply_and_execute_event(PendingEvent::Damage {
        source: GroupId(99),
        target: mtg_core::TargetChoice::Object(act_id),
        amount: Qty::from(2),
        is_combat: false,
        qty: mtg_core::Qty::ONE,
    });

    let ogre = game.battlefield.find(act_id).expect("find ogre");
    assert_eq!(ogre.state.marked_damage, 4);
}

#[test]
fn test_token_batch_doubling_counted() {
    let cat = Arc::new(SimpleCatalog::new());
    let mut game = setup_game(cat);

    let rep_id = game.gen_replacement_id();
    game.add_replacement_effect(ReplacementEffectRecord {
        id: rep_id,
        source: GroupId(1),
        source_name: "Test Parallel Process".to_string(),
        controller: 0,
        effect: ReplacementEffect {
            is_self: false,
            condition: None,
            kind: ReplacementKind::TokenCreation {
                player: PlayerFilter::You,
                multiplier: 2,
            },
        },
        duration: EffectDuration::WhileSourceOnBattlefield,
        remaining_shield: None,
    });

    let tok_def = TokenDef {
        name: "Test Soldier".to_string(),
        power: Some(1),
        toughness: Some(1),
        colors: vec![],
        subtypes: vec!["Soldier".to_string()],
        card_types: vec![CardType::Creature],
        supertypes: vec![],
        keywords: vec![],
        abilities: vec![],
        mana_cost: None,
        enchant: None,
        source: None,
        copy_art: None,
        back: None,
        room: None,
        interchangeable_key: None,
        granter: None,
    };

    // Create 1,000 tokens in one batch
    game.apply_and_execute_event(PendingEvent::CreateTokens {
        seat: 0,
        definition: tok_def,
        qty: Qty::from(1000),
    });

    // Single group with qty 2,000
    assert_eq!(game.battlefield.groups.len(), 1);
    assert_eq!(game.battlefield.groups[0].qty, Qty::from(2000));
}

#[test]
fn test_life_gain_replacement() {
    let cat = Arc::new(SimpleCatalog::new());
    let mut game = setup_game(cat);

    let rep_id = game.gen_replacement_id();
    game.add_replacement_effect(ReplacementEffectRecord {
        id: rep_id,
        source: GroupId(1),
        source_name: "Test Angel Feather".to_string(),
        controller: 0,
        effect: ReplacementEffect {
            is_self: false,
            condition: None,
            kind: ReplacementKind::LifeGain {
                player: PlayerFilter::You,
                modification: LifeGainModification::Add(Value::Fixed(Qty::ONE)),
            },
        },
        duration: EffectDuration::WhileSourceOnBattlefield,
        remaining_shield: None,
    });

    // Gain 3 life -> becomes 4
    game.apply_and_execute_event(PendingEvent::LifeGain {
        player: 0,
        amount: Qty::from(3),
    });

    assert_eq!(game.players[0].life, Qty::from(24));
}

#[test]
fn test_damage_prevention_shields_countdown() {
    let cat = Arc::new(SimpleCatalog::new());
    let mut game = setup_game(cat);

    let rep_id = game.gen_replacement_id();
    game.add_replacement_effect(ReplacementEffectRecord {
        id: rep_id,
        source: GroupId(1),
        source_name: "Test Divine Aegis".to_string(),
        controller: 0,
        effect: ReplacementEffect {
            is_self: false,
            condition: None,
            kind: ReplacementKind::Damage {
                source_filter: None,
                target_filter: Some(DamageTargetFilter::Player(PlayerFilter::You)),
                is_combat: None,
                modification: DamageModification::PreventNext(Value::Fixed(Qty::from(5))),
            },
        },
        duration: EffectDuration::UntilEndOfTurn,
        remaining_shield: Some(Qty::from(5)),
    });

    // First hit: 3 damage -> 0 dealt, 2 shield remains
    game.apply_and_execute_event(PendingEvent::Damage {
        source: GroupId(99),
        target: mtg_core::TargetChoice::Player(PlayerId(0)),
        amount: Qty::from(3),
        is_combat: false,
        qty: mtg_core::Qty::ONE,
    });
    assert_eq!(game.players[0].life, Qty::from(20));

    let shield = game
        .replacement_effects
        .iter()
        .find(|r| r.id == rep_id)
        .and_then(|r| r.remaining_shield.clone());
    assert_eq!(shield, Some(Qty::from(2)));

    // Second hit: 4 damage -> 2 absorbed, 2 dealt!
    game.apply_and_execute_event(PendingEvent::Damage {
        source: GroupId(99),
        target: mtg_core::TargetChoice::Player(PlayerId(0)),
        amount: Qty::from(4),
        is_combat: false,
        qty: mtg_core::Qty::ONE,
    });
    assert_eq!(game.players[0].life, Qty::from(18));
}

#[test]
fn test_damage_cant_be_prevented_overrides_prevention() {
    let cat = Arc::new(SimpleCatalog::new());
    let mut game = setup_game(cat);

    // Prevention effect active
    let prev_id = game.gen_replacement_id();
    game.add_replacement_effect(ReplacementEffectRecord {
        id: prev_id,
        source: GroupId(1),
        source_name: "Test Fog".to_string(),
        controller: 0,
        effect: ReplacementEffect {
            is_self: false,
            condition: None,
            kind: ReplacementKind::Damage {
                source_filter: None,
                target_filter: None,
                is_combat: None,
                modification: DamageModification::PreventAll,
            },
        },
        duration: EffectDuration::UntilEndOfTurn,
        remaining_shield: None,
    });

    // "Damage can't be prevented" active
    let unprev_id = game.gen_replacement_id();
    game.add_replacement_effect(ReplacementEffectRecord {
        id: unprev_id,
        source: GroupId(2),
        source_name: "Test Skullcrack Shape".to_string(),
        controller: 1,
        effect: ReplacementEffect {
            is_self: false,
            condition: None,
            kind: ReplacementKind::DamageCantBePrevented,
        },
        duration: EffectDuration::UntilEndOfTurn,
        remaining_shield: None,
    });

    // Deal 4 damage to player 0 -> prevention bypassed!
    game.apply_and_execute_event(PendingEvent::Damage {
        source: GroupId(99),
        target: mtg_core::TargetChoice::Player(PlayerId(0)),
        amount: Qty::from(4),
        is_combat: false,
        qty: mtg_core::Qty::ONE,
    });

    assert_eq!(game.players[0].life, Qty::from(16));
}

#[test]
fn test_affected_player_choice_rule_616_1() {
    let cat = Arc::new(SimpleCatalog::new());
    let mut game = setup_game(cat);

    // Effect A: double damage dealt to seat 0
    let rep_a = game.gen_replacement_id();
    game.add_replacement_effect(ReplacementEffectRecord {
        id: rep_a,
        source: GroupId(1),
        source_name: "Test Furnace".to_string(),
        controller: 1,
        effect: ReplacementEffect {
            is_self: false,
            condition: None,
            kind: ReplacementKind::Damage {
                source_filter: None,
                target_filter: Some(DamageTargetFilter::Player(PlayerFilter::Opponent)),
                is_combat: None,
                modification: DamageModification::Double,
            },
        },
        duration: EffectDuration::WhileSourceOnBattlefield,
        remaining_shield: None,
    });

    // Effect B: add 1 damage dealt to seat 0
    let rep_b = game.gen_replacement_id();
    game.add_replacement_effect(ReplacementEffectRecord {
        id: rep_b,
        source: GroupId(2),
        source_name: "Test Torment".to_string(),
        controller: 1,
        effect: ReplacementEffect {
            is_self: false,
            condition: None,
            kind: ReplacementKind::Damage {
                source_filter: None,
                target_filter: Some(DamageTargetFilter::Player(PlayerFilter::Opponent)),
                is_combat: None,
                modification: DamageModification::Add(Value::Fixed(Qty::ONE)),
            },
        },
        duration: EffectDuration::WhileSourceOnBattlefield,
        remaining_shield: None,
    });

    // Start event: 2 damage to player 0
    game.apply_and_execute_event(PendingEvent::Damage {
        source: GroupId(99),
        target: mtg_core::TargetChoice::Player(PlayerId(0)),
        amount: Qty::from(2),
        is_combat: false,
        qty: mtg_core::Qty::ONE,
    });

    // Game should pause with DecisionRequest::ChooseReplacement
    match game.pending_request.take() {
        Some(DecisionRequest::ChooseReplacement { seat, options, .. }) => {
            assert_eq!(seat, 0);
            assert_eq!(options.len(), 2);
            // Player chooses option 0 (rep_a: double first: 2 * 2 = 4, then +1 = 5)
            game.submit(Decision::ChooseReplacement { option_index: 0 })
                .expect("submit replacement choice");
        }
        _ => panic!("Expected DecisionRequest::ChooseReplacement"),
    }

    // After applying both (double then +1): final damage is 5 -> life becomes 15
    assert_eq!(game.players[0].life, Qty::from(15));
}

#[test]
fn test_prevent_all_combat_damage() {
    let cat = Arc::new(SimpleCatalog::new());
    let mut game = setup_game(cat);

    let rep_id = game.gen_replacement_id();
    game.add_replacement_effect(ReplacementEffectRecord {
        id: rep_id,
        source: GroupId(1),
        source_name: "Test Fog".to_string(),
        controller: 0,
        effect: ReplacementEffect {
            is_self: false,
            condition: None,
            kind: ReplacementKind::Damage {
                source_filter: None,
                target_filter: None,
                is_combat: Some(true),
                modification: DamageModification::PreventAll,
            },
        },
        duration: EffectDuration::UntilEndOfTurn,
        remaining_shield: None,
    });

    let att_gid = game.gen_group_id();
    let att_state = ObjectState::new_token(
        TokenDef {
            name: "Test Attacker".to_string(),
            power: Some(4),
            toughness: Some(4),
            colors: vec![],
            subtypes: vec![],
            card_types: vec![CardType::Creature],
            supertypes: vec![],
            keywords: vec![],
            abilities: vec![],
            mana_cost: None,
            enchant: None,
            source: None,
            copy_art: None,
            back: None,
            room: None,
            interchangeable_key: None,
            granter: None,
        },
        PlayerId(1),
    );
    game.battlefield.insert(att_state, Qty::ONE, false, att_gid);
    game.attacks.push(mtg_core::AttackDeclaration {
        attacker_group: att_gid,
        qty: Qty::ONE,
        target: mtg_core::AttackTarget::Player(0),
        defender_seat: 0,
    });
    game.phase = mtg_core::Phase::Combat;
    game.step = mtg_core::Step::CombatDamage;

    game.advance();

    assert_eq!(game.players[0].life, Qty::from(20));
}

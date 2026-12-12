use mtg_core::{
    CardDef, CardType, ContinuousEffectRecord, FormatConfig, Game, ObjectState, PlayerId, Qty,
    SimpleCatalog, Step,
};
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::trigger::Condition;
use mtg_ir::{Ability, CardFace, StaticAbility};
use std::sync::Arc;

fn make_test_game() -> (Game, Arc<SimpleCatalog>) {
    let mut catalog = SimpleCatalog::new();

    // Base creature: 2/2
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

    // Wolf creature: 1/1
    catalog.add(CardDef::from_face(
        "test-wolf",
        CardFace {
            name: "Test Wolf".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(1),
            toughness: Some(1),
            ..Default::default()
        },
    ));

    // Island land
    catalog.add(CardDef::from_face(
        "test-island",
        CardFace {
            name: "Test Island".to_string(),
            card_types: vec![CardType::Land],
            subtypes: vec!["Island".to_string()],
            ..Default::default()
        },
    ));

    // Anthem enchantment
    catalog.add(CardDef::from_face(
        "test-anthem",
        CardFace {
            name: "Test Anthem".to_string(),
            card_types: vec![CardType::Enchantment],
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::And(vec![
                    Filter::Controller(TargetController::You),
                    Filter::HasType(CardType::Creature),
                ]),
                modifications: vec![ContinuousModification::ModifyPt {
                    power: 1,
                    toughness: 1,
                }],
                condition: None,
                replacement: None,
            })],
            ..Default::default()
        },
    ));

    // Chief: "Other creatures you control get +1/+1"
    catalog.add(CardDef::from_face(
        "test-chief",
        CardFace {
            name: "Test Chief".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::And(vec![
                    Filter::Controller(TargetController::You),
                    Filter::HasType(CardType::Creature),
                    Filter::Not(Box::new(Filter::SelfRef)),
                ]),
                modifications: vec![ContinuousModification::ModifyPt {
                    power: 1,
                    toughness: 1,
                }],
                condition: None,
                replacement: None,
            })],
            ..Default::default()
        },
    ));

    // Conditional pump: ~ gets +2/+2 as long as you control an Island
    catalog.add(CardDef::from_face(
        "test-water-warrior",
        CardFace {
            name: "Test Water Warrior".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(1),
            toughness: Some(1),
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::SelfRef,
                modifications: vec![ContinuousModification::ModifyPt {
                    power: 2,
                    toughness: 2,
                }],
                condition: Some(Condition::YouControl(Filter::HasSubtype(
                    "Island".to_string(),
                ))),
                replacement: None,
            })],
            ..Default::default()
        },
    ));

    // Artifact: Clay Idol
    catalog.add(CardDef::from_face(
        "test-clay-idol",
        CardFace {
            name: "Test Clay Idol".to_string(),
            card_types: vec![CardType::Artifact],
            ..Default::default()
        },
    ));

    // Defender: 1/4
    catalog.add(CardDef::from_face(
        "test-defender",
        CardFace {
            name: "Test Defender".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(1),
            toughness: Some(4),
            ..Default::default()
        },
    ));

    // Humility: Creatures lose all abilities
    catalog.add(CardDef::from_face(
        "test-humility",
        CardFace {
            name: "Test Humility".to_string(),
            card_types: vec![CardType::Enchantment],
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::HasType(CardType::Creature),
                modifications: vec![ContinuousModification::LoseAllAbilities],
                condition: None,
                replacement: None,
            })],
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
    game.phase = mtg_core::Phase::PreCombatMain;
    game.step = mtg_core::Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);

    (game, cat_arc)
}

#[test]
fn test_layer_7_sublayers_cda_set_modify_counters_switch() {
    let (mut game, _) = make_test_game();

    // Spawn a 2/2 creature for seat 0
    let gid = game.gen_group_id();
    let state = ObjectState::new_card("test-bear", PlayerId(0));
    game.battlefield.insert(state, Qty::ONE, false, gid);

    let group = game.battlefield.find(gid).unwrap().clone();

    // 1. Initial base stats: 2/2
    let chars = game.compute_characteristics(&group);
    assert_eq!(chars.power, Some(2));
    assert_eq!(chars.toughness, Some(2));

    // 2. Add Layer 7a CDA: defines P/T as 3/3
    let eff_cda = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_cda,
        timestamp: 10,
        source: gid,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::SetPtCda {
            power: Value::Fixed(Qty::from(3)),
            toughness: Value::Fixed(Qty::from(3)),
        },
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    let chars = game.compute_characteristics(&group);
    assert_eq!(chars.power, Some(3));
    assert_eq!(chars.toughness, Some(3));

    // 3. Add Layer 7b Set: sets P/T to 4/4 (even with an earlier timestamp, 7b overrides 7a)
    let eff_set = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_set,
        timestamp: 5, // earlier timestamp than CDA
        source: gid,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::SetPt {
            power: Value::Fixed(Qty::from(4)),
            toughness: Value::Fixed(Qty::from(4)),
        },
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    let chars = game.compute_characteristics(&group);
    assert_eq!(chars.power, Some(4));
    assert_eq!(chars.toughness, Some(4));

    // 4. Add Layer 7c Modify: +2/+1
    let eff_mod = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_mod,
        timestamp: 1,
        source: gid,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::ModifyPt {
            power: 2,
            toughness: 1,
        },
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    // Also add one +1/+1 counter (+1/+1) to the object state
    let group_mut = game.battlefield.find_mut(gid).unwrap();
    group_mut.state.counters.insert(CounterKind::P1P1, Qty::ONE);
    let group = game.battlefield.find(gid).unwrap().clone();

    // Total in 7c: base 4 + mod 2 + counter 1 = 7 power; base 4 + mod 1 + counter 1 = 6 toughness
    let chars = game.compute_characteristics(&group);
    assert_eq!(chars.power, Some(7));
    assert_eq!(chars.toughness, Some(6));

    // 5. Add Layer 7d Switch: switches P/T from 7/6 to 6/7
    let eff_switch = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_switch,
        timestamp: 2, // earlier timestamp
        source: gid,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::SwitchPt,
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    let chars = game.compute_characteristics(&group);
    assert_eq!(chars.power, Some(6));
    assert_eq!(chars.toughness, Some(7));
}

#[test]
fn test_same_layer_timestamp_order() {
    let (mut game, _) = make_test_game();

    let gid = game.gen_group_id();
    let state = ObjectState::new_card("test-bear", PlayerId(0));
    game.battlefield.insert(state, Qty::ONE, false, gid);

    let group = game.battlefield.find(gid).unwrap().clone();

    // Effect A (timestamp 1): sets base P/T to 4/4
    let eff_a = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_a,
        timestamp: 1,
        source: gid,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::SetPt {
            power: Value::Fixed(Qty::from(4)),
            toughness: Value::Fixed(Qty::from(4)),
        },
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    // Effect B (timestamp 2): sets base P/T to 5/5
    let eff_b = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_b,
        timestamp: 2,
        source: gid,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::SetPt {
            power: Value::Fixed(Qty::from(5)),
            toughness: Value::Fixed(Qty::from(5)),
        },
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    // Timestamp 2 wins over timestamp 1
    let chars = game.compute_characteristics(&group);
    assert_eq!(chars.power, Some(5));
    assert_eq!(chars.toughness, Some(5));

    // Change timestamps: Effect A gets timestamp 3
    game.continuous_effects[0].timestamp = 3;
    game.bump_characteristics_generation();
    let chars = game.compute_characteristics(&group);
    assert_eq!(chars.power, Some(4));
    assert_eq!(chars.toughness, Some(4));
}

#[test]
fn test_layer_6_ability_removal_lose_all_abilities() {
    let (mut game, _) = make_test_game();

    let gid = game.gen_group_id();
    let state = ObjectState::new_card("test-chief", PlayerId(0));
    game.battlefield.insert(state, Qty::ONE, false, gid);

    let group = game.battlefield.find(gid).unwrap().clone();

    // Before removal, chief has its static ability
    let chars = game.compute_characteristics(&group);
    assert_eq!(chars.abilities.len(), 1);

    // Apply Layer 6 LoseAllAbilities
    let eff_lose = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_lose,
        timestamp: 1,
        source: gid,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::LoseAllAbilities,
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    let chars = game.compute_characteristics(&group);
    assert_eq!(chars.abilities.len(), 0);
    assert_eq!(chars.keywords.len(), 0);
}

#[test]
fn test_static_anthem_dynamic_filter() {
    let (mut game, _) = make_test_game();

    // Bear 1 enters
    let b1_gid = game.gen_group_id();
    let b1_state = ObjectState::new_card("test-bear", PlayerId(0));
    game.battlefield.insert(b1_state, Qty::ONE, false, b1_gid);

    let b1 = game.battlefield.find(b1_gid).unwrap().clone();
    assert_eq!(game.effective_power(&b1), Some(2));
    assert_eq!(game.effective_toughness(&b1), Some(2));

    // Anthem enters
    let anthem_gid = game.gen_group_id();
    let anthem_state = ObjectState::new_card("test-anthem", PlayerId(0));
    game.battlefield
        .insert(anthem_state, Qty::ONE, false, anthem_gid);

    // Bear 1 now has +1/+1 -> 3/3
    let b1 = game.battlefield.find(b1_gid).unwrap().clone();
    assert_eq!(game.effective_power(&b1), Some(3));
    assert_eq!(game.effective_toughness(&b1), Some(3));

    // Wolf enters later (1/1)
    let w_gid = game.gen_group_id();
    let w_state = ObjectState::new_card("test-wolf", PlayerId(0));
    game.battlefield.insert(w_state, Qty::ONE, false, w_gid);

    // Wolf gets +1/+1 -> 2/2 dynamically
    let w = game.battlefield.find(w_gid).unwrap().clone();
    assert_eq!(game.effective_power(&w), Some(2));
    assert_eq!(game.effective_toughness(&w), Some(2));

    // Anthem leaves battlefield
    game.battlefield.groups.retain(|g| g.id != anthem_gid);

    // Bear returns to 2/2 and Wolf returns to 1/1
    let b1 = game.battlefield.find(b1_gid).unwrap().clone();
    let w = game.battlefield.find(w_gid).unwrap().clone();
    assert_eq!(game.effective_power(&b1), Some(2));
    assert_eq!(game.effective_toughness(&b1), Some(2));
    assert_eq!(game.effective_power(&w), Some(1));
    assert_eq!(game.effective_toughness(&w), Some(1));
}

#[test]
fn test_static_other_creatures_pump() {
    let (mut game, _) = make_test_game();

    // Chief enters
    let chief_gid = game.gen_group_id();
    let chief_state = ObjectState::new_card("test-chief", PlayerId(0));
    game.battlefield
        .insert(chief_state, Qty::ONE, false, chief_gid);

    // Bear enters
    let bear_gid = game.gen_group_id();
    let bear_state = ObjectState::new_card("test-bear", PlayerId(0));
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_gid);

    let chief = game.battlefield.find(chief_gid).unwrap().clone();
    let bear = game.battlefield.find(bear_gid).unwrap().clone();

    // Chief is NOT pumped (it pumps other creatures): 2/2
    assert_eq!(game.effective_power(&chief), Some(2));
    assert_eq!(game.effective_toughness(&chief), Some(2));

    // Bear IS pumped: 2 + 1 = 3/3
    assert_eq!(game.effective_power(&bear), Some(3));
    assert_eq!(game.effective_toughness(&bear), Some(3));
}

#[test]
fn test_static_condition_island_control() {
    let (mut game, _) = make_test_game();

    // Water Warrior enters
    let warrior_gid = game.gen_group_id();
    let warrior_state = ObjectState::new_card("test-water-warrior", PlayerId(0));
    game.battlefield
        .insert(warrior_state, Qty::ONE, false, warrior_gid);

    let warrior = game.battlefield.find(warrior_gid).unwrap().clone();

    // No Island: 1/1
    assert_eq!(game.effective_power(&warrior), Some(1));
    assert_eq!(game.effective_toughness(&warrior), Some(1));

    // Island enters
    let island_gid = game.gen_group_id();
    let island_state = ObjectState::new_card("test-island", PlayerId(0));
    game.battlefield
        .insert(island_state, Qty::ONE, false, island_gid);

    // With Island: gets +2/+2 -> 3/3
    let warrior = game.battlefield.find(warrior_gid).unwrap().clone();
    assert_eq!(game.effective_power(&warrior), Some(3));
    assert_eq!(game.effective_toughness(&warrior), Some(3));

    // Island leaves
    game.battlefield.groups.retain(|g| g.id != island_gid);

    // Back to 1/1
    let warrior = game.battlefield.find(warrior_gid).unwrap().clone();
    assert_eq!(game.effective_power(&warrior), Some(1));
    assert_eq!(game.effective_toughness(&warrior), Some(1));
}

#[test]
fn test_cant_attack_cant_block_cant_be_blocked() {
    let (mut game, _) = make_test_game();

    let gid = game.gen_group_id();
    let state = ObjectState::new_card("test-bear", PlayerId(0));
    game.battlefield.insert(state, Qty::ONE, false, gid);

    let group = game.battlefield.find(gid).unwrap().clone();

    // By default, bear has none of the restrictions
    let chars = game.compute_characteristics(&group);
    assert!(!chars.cant_attack);
    assert!(!chars.cant_block);
    assert!(!chars.cant_be_blocked);

    // Add CantAttack
    let eff_att = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_att,
        timestamp: 1,
        source: gid,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::CantAttack,
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    let chars = game.compute_characteristics(&group);
    assert!(chars.cant_attack);
    assert!(!chars.cant_block);

    // Add CantBlock and CantBeBlocked
    let eff_blk = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_blk,
        timestamp: 2,
        source: gid,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::CantBlock,
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    let eff_unblk = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_unblk,
        timestamp: 3,
        source: gid,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::CantBeBlocked,
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    let chars = game.compute_characteristics(&group);
    assert!(chars.cant_attack);
    assert!(chars.cant_block);
    assert!(chars.cant_be_blocked);
}

#[test]
fn test_cleanup_step_expires_until_end_of_turn() {
    let (mut game, _) = make_test_game();

    let gid = game.gen_group_id();
    let state = ObjectState::new_card("test-bear", PlayerId(0));
    game.battlefield.insert(state, Qty::ONE, false, gid);

    let eff_id = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_id,
        timestamp: 1,
        source: gid,
        controller: 0,
        duration: EffectDuration::UntilEndOfTurn,
        modification: ContinuousModification::ModifyPt {
            power: 3,
            toughness: 3,
        },
        filter: None,
        condition: None,
    });
    // Locked-in effect
    let group = game.battlefield.find_mut(gid).unwrap();
    group.state.applied_effects.push(eff_id);

    let group = game.battlefield.find(gid).unwrap().clone();
    assert_eq!(game.effective_power(&group), Some(5));
    assert_eq!(game.effective_toughness(&group), Some(5));

    // Advance to cleanup step
    game.step = Step::Cleanup;
    game.active_player = 0;
    let _ = game.advance();

    // Effect should have expired
    assert!(!game.continuous_effects.iter().any(|e| e.id == eff_id));
    let group = game.battlefield.find(gid).unwrap().clone();
    assert!(!group.state.applied_effects.contains(&eff_id));
    assert_eq!(game.effective_power(&group), Some(2));
    assert_eq!(game.effective_toughness(&group), Some(2));
}

#[test]
fn test_rule_613_8a_type_change_and_anthem_dependency() {
    let (mut game, _) = make_test_game();

    // 1. Cross-layer dependency: Animate artifact (Layer 4) + Anthem (Layer 7c).
    // Anthem has timestamp 5 (earlier).
    // Animate effect has timestamp 20 (later).
    // Clay idol starts as pure artifact.
    let idol_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-clay-idol", PlayerId(0)),
        Qty::ONE,
        false,
        idol_id,
    );

    // Anthem: creatures get +1/+1 (Layer 7c, timestamp 5)
    let anthem_id = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: anthem_id,
        timestamp: 5,
        source: idol_id,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::ModifyPt {
            power: 1,
            toughness: 1,
        },
        filter: Some(Filter::HasType(CardType::Creature)),
        condition: None,
    });

    // Animate: Artifacts are 1/1 creatures (Layer 4 + Layer 7b, timestamp 20)
    let anim_type_id = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: anim_type_id,
        timestamp: 20,
        source: idol_id,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::AddType(CardType::Creature),
        filter: Some(Filter::HasType(CardType::Artifact)),
        condition: None,
    });
    let anim_pt_id = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: anim_pt_id,
        timestamp: 21,
        source: idol_id,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::SetPt {
            power: Value::Fixed(Qty::from(1)),
            toughness: Value::Fixed(Qty::from(1)),
        },
        filter: Some(Filter::HasType(CardType::Artifact)),
        condition: None,
    });

    let idol = game.battlefield.find(idol_id).unwrap().clone();
    let chars = game.compute_characteristics(&idol);
    assert!(chars.card_types.contains(&CardType::Artifact));
    assert!(chars.card_types.contains(&CardType::Creature));
    // Layer 7b sets base to 1/1, then Layer 7c modifies by +1/+1 -> 2/2!
    assert_eq!(chars.power, Some(2));
    assert_eq!(chars.toughness, Some(2));

    // 2. Same-layer type dependency (Rule 613.8a):
    // Effect A (timestamp 1): "Creatures are also Enchantments" (filter: Creature, AddType Enchantment)
    // Effect B (timestamp 2): "Artifacts are also Creatures" (filter: Artifact, AddType Creature)
    // A depends on B because applying B changes what A applies to!
    let (mut game2, _) = make_test_game();
    let clay_id = game2.gen_group_id();
    game2.battlefield.insert(
        ObjectState::new_card("test-clay-idol", PlayerId(0)),
        Qty::ONE,
        false,
        clay_id,
    );

    let eff_a = game2.gen_effect_id();
    game2.continuous_effects.push(ContinuousEffectRecord {
        id: eff_a,
        timestamp: 1,
        source: clay_id,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::AddType(CardType::Enchantment),
        filter: Some(Filter::HasType(CardType::Creature)),
        condition: None,
    });

    let eff_b = game2.gen_effect_id();
    game2.continuous_effects.push(ContinuousEffectRecord {
        id: eff_b,
        timestamp: 2,
        source: clay_id,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::AddType(CardType::Creature),
        filter: Some(Filter::HasType(CardType::Artifact)),
        condition: None,
    });

    let clay = game2.battlefield.find(clay_id).unwrap().clone();
    let chars2 = game2.compute_characteristics(&clay);
    assert!(chars2.card_types.contains(&CardType::Artifact));
    assert!(chars2.card_types.contains(&CardType::Creature));
    assert!(chars2.card_types.contains(&CardType::Enchantment));
}

#[test]
fn test_rule_613_8a_ability_removal_existence_dependency() {
    let (mut game, _) = make_test_game();

    // Spawn Chief: 2/2 creature with "Other creatures you control get +1/+1" (Layer 7c)
    let chief_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-chief", PlayerId(0)),
        Qty::ONE,
        false,
        chief_id,
    );

    // Spawn Bear: 2/2 creature
    let bear_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-bear", PlayerId(0)),
        Qty::ONE,
        false,
        bear_id,
    );

    // Before humility: Chief is 2/2, Bear is pumped to 3/3
    let bear = game.battlefield.find(bear_id).unwrap().clone();
    assert_eq!(game.effective_power(&bear), Some(3));
    assert_eq!(game.effective_toughness(&bear), Some(3));

    // Now spawn Humility: "Creatures lose all abilities" (Layer 6)
    let hum_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-humility", PlayerId(0)),
        Qty::ONE,
        false,
        hum_id,
    );

    // Chief loses all abilities in Layer 6.
    // Therefore, Chief's static ability ceases to exist and does NOT apply in Layer 7c!
    let bear = game.battlefield.find(bear_id).unwrap().clone();
    let chief = game.battlefield.find(chief_id).unwrap().clone();
    assert_eq!(game.effective_power(&bear), Some(2));
    assert_eq!(game.effective_toughness(&bear), Some(2));
    assert_eq!(game.effective_power(&chief), Some(2));
    assert_eq!(game.effective_toughness(&chief), Some(2));
}

#[test]
fn test_rule_613_8b_dependency_loop_resolved_by_timestamp() {
    let (mut game, _) = make_test_game();

    let idol_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-clay-idol", PlayerId(0)),
        Qty::ONE,
        false,
        idol_id,
    );

    // Dependency loop in Layer 4:
    // Effect A (timestamp 10): "Artifacts are Creatures" (filter: Artifact, AddType Creature)
    // Effect B (timestamp 20): "Creatures are Artifacts" (filter: Creature, AddType Artifact)
    // Applying A changes what B applies to; applying B changes what A applies to.
    let eff_a = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_a,
        timestamp: 10,
        source: idol_id,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::AddType(CardType::Creature),
        filter: Some(Filter::HasType(CardType::Artifact)),
        condition: None,
    });

    let eff_b = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_b,
        timestamp: 20,
        source: idol_id,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::AddType(CardType::Artifact),
        filter: Some(Filter::HasType(CardType::Creature)),
        condition: None,
    });

    // Rule 613.8b: Must not panic or loop infinitely; resolves in timestamp order!
    let idol = game.battlefield.find(idol_id).unwrap().clone();
    let chars = game.compute_characteristics(&idol);
    assert!(chars.card_types.contains(&CardType::Artifact));
    assert!(chars.card_types.contains(&CardType::Creature));
}

#[test]
fn test_rule_613_4c_and_613_4d_switch_after_modify() {
    let (mut game, _) = make_test_game();

    // 1/4 Defender
    let def_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-defender", PlayerId(0)),
        Qty::ONE,
        false,
        def_id,
    );

    // In 7c: +2/+0
    let eff_mod = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_mod,
        timestamp: 1,
        source: def_id,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::ModifyPt {
            power: 2,
            toughness: 0,
        },
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    // In 7d: Switch power and toughness
    let eff_sw = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_sw,
        timestamp: 2,
        source: def_id,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::SwitchPt,
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    let def = game.battlefield.find(def_id).unwrap().clone();
    let chars = game.compute_characteristics(&def);
    // 1/4 with +2/+0 is 3/4 in 7c, then switched in 7d to 4/3!
    assert_eq!(chars.power, Some(4));
    assert_eq!(chars.toughness, Some(3));
}

#[test]
fn test_rule_613_layer_trace_order() {
    let (mut game, _) = make_test_game();

    // 1/4 Defender
    let def_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-defender", PlayerId(0)),
        Qty::ONE,
        false,
        def_id,
    );

    // Layer 7c: +2/+0
    let eff_mod = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_mod,
        timestamp: 5,
        source: def_id,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::ModifyPt {
            power: 2,
            toughness: 0,
        },
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    // Layer 7d: Switch power and toughness
    let eff_sw = game.gen_effect_id();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: eff_sw,
        timestamp: 10,
        source: def_id,
        controller: 0,
        duration: EffectDuration::Indefinite,
        modification: ContinuousModification::SwitchPt,
        filter: Some(Filter::SelfRef),
        condition: None,
    });

    let trace = game.get_layer_trace(def_id).expect("trace should exist");
    assert_eq!(trace.len(), 3);

    // Step 0: Base characteristic (Layer 1 Copiable)
    assert_eq!(trace[0].layer, mtg_ir::continuous::Layer::Copy);
    assert_eq!(trace[0].characteristic, "base");
    assert_eq!(trace[0].value_after, "1/4");

    // Step 1: Layer 7c modification
    assert_eq!(trace[1].layer, mtg_ir::continuous::Layer::Pt7cModify);
    assert_eq!(trace[1].value_after, "3/4");
    assert_eq!(trace[1].effect_id, Some(eff_mod));

    // Step 2: Layer 7d switch
    assert_eq!(trace[2].layer, mtg_ir::continuous::Layer::Pt7dSwitch);
    assert_eq!(trace[2].value_after, "4/3");
    assert_eq!(trace[2].effect_id, Some(eff_sw));
}

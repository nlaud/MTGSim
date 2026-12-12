use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, Group, GroupId, ObjectKind,
    ObjectState, PlayerId, Qty, SimpleCatalog, TargetChoice,
};
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{CounterKind, PlayerRef, Value};
use mtg_ir::replacement::{ReplacementEffect, ReplacementKind};
use mtg_ir::target::{TargetFilter, TargetSpec};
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

/// Rule 707.2: Copiable values include Layer 1 copy effects and face-down status,
/// but ignore counters, anthems, and modifications in other layers.
#[test]
fn test_copiable_values_rule_707_2() {
    let mut cat = SimpleCatalog::new();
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
    // An anthem that gives +1/+1 to creatures (Layer 7c)
    cat.add(CardDef::from_face(
        "test-monument",
        CardFace {
            name: "Test Monument".to_string(),
            card_types: vec![CardType::Artifact],
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::HasType(CardType::Creature),
                modifications: vec![ContinuousModification::ModifyPt {
                    power: 1,
                    toughness: 1,
                }],
                condition: None,
                replacement: None,
            })],
            ..CardFace::default()
        },
    ));

    let cat = Arc::new(cat);
    let mut game = setup_game(cat);

    // Put monument and bear on the battlefield
    let mon_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-monument", PlayerId(0)),
        Qty::ONE,
        false,
        mon_id,
    );

    let bear_id = game.gen_group_id();
    let mut bear_state = ObjectState::new_card("test-bear", PlayerId(0));
    bear_state.counters.insert(CounterKind::P1P1, Qty::from(2)); // +2/+2 in counters
    game.battlefield
        .insert(bear_state, Qty::ONE, false, bear_id);
    game.bump_characteristics_generation();

    // Check full characteristics: 2/2 base + 1/1 anthem + 2/2 counters = 5/5
    let bear_group = game.battlefield.find(bear_id).unwrap();
    let chars = game.compute_characteristics(bear_group);
    assert_eq!(chars.power, Some(5));
    assert_eq!(chars.toughness, Some(5));

    // Rule 707.2: Copiable values are ONLY Layer 1 (2/2 base, no counters, no anthem)
    let copiable = game.copiable_values_of(bear_id).expect("copiable values");
    assert_eq!(copiable.name, "Test Bear");
    assert_eq!(copiable.power, Some(2));
    assert_eq!(copiable.toughness, Some(2));

    // Face-down creature: Rule 707.2 copiable values are 2/2 colorless with no name or types
    let fd_id = game.gen_group_id();
    let mut fd_state = ObjectState::new_card("test-bear", PlayerId(0));
    fd_state.face_down = true;
    game.battlefield.insert(fd_state, Qty::ONE, false, fd_id);
    game.bump_characteristics_generation();

    let fd_copiable = game.copiable_values_of(fd_id).expect("fd copiable");
    assert_eq!(fd_copiable.power, Some(2));
    assert_eq!(fd_copiable.toughness, Some(2));
    assert_eq!(fd_copiable.name, "");
    assert!(fd_copiable.colors.is_empty());
}

/// "Create a token that's a copy of target creature, except it has haste"
#[test]
fn test_create_token_copy_with_exceptions() {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-gargoyle",
        CardFace {
            name: "Test Gargoyle".to_string(),
            card_types: vec![CardType::Artifact, CardType::Creature],
            power: Some(3),
            toughness: Some(4),
            abilities: vec![Ability::Keyword(KeywordId::Flying)],
            ..CardFace::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-duplication",
        CardFace {
            name: "Test Duplication".to_string(),
            card_types: vec![CardType::Sorcery],
            abilities: vec![Ability::Spell(vec![Effect::CreateTokenCopy {
                target: TargetSpec::new(
                    TargetFilter::Permanent(Filter::HasType(CardType::Creature)),
                    1,
                ),
                count: Value::Fixed(Qty::from(3)),
                exceptions: vec![ContinuousModification::AddKeyword(KeywordId::Haste)],
                player: PlayerRef::You,
            }])],
            ..CardFace::default()
        },
    ));

    let cat = Arc::new(cat);
    let mut game = setup_game(cat);

    let targ_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-gargoyle", PlayerId(0)),
        Qty::ONE,
        false,
        targ_id,
    );

    // Cast and resolve duplication targeting the gargoyle
    let spell_id = game.gen_group_id();
    let mut spell_state = ObjectState::new_card("test-duplication", PlayerId(0));
    spell_state.targets = vec![TargetChoice::Object(targ_id)];
    game.stack
        .push_top(Group::new(spell_id, Qty::ONE, spell_state));

    game.resolve_top_of_stack();

    // Verify token was created: batch of 3 in ONE pile!
    let tokens: Vec<&Group> = game
        .battlefield
        .groups
        .iter()
        .filter(|g| matches!(g.state.kind, ObjectKind::Token(_)))
        .collect();
    assert_eq!(tokens.len(), 1, "Counted batch makes 1 pile of tokens");
    assert_eq!(tokens[0].qty, Qty::from(3));

    let chars = game.compute_characteristics(tokens[0]);
    assert_eq!(chars.name, "Test Gargoyle");
    assert_eq!(chars.power, Some(3));
    assert_eq!(chars.toughness, Some(4));
    assert!(chars.keywords.contains(&KeywordId::Flying));
    assert!(
        chars.keywords.contains(&KeywordId::Haste),
        "Exception granted haste"
    );
}

/// "You may have this enter as a copy of any creature on the battlefield" (Clone / Rule 707)
#[test]
fn test_enters_as_copy_clone() {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-colossus",
        CardFace {
            name: "Test Colossus".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(8),
            toughness: Some(8),
            abilities: vec![Ability::Keyword(KeywordId::Trample)],
            ..CardFace::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-mimic",
        CardFace {
            name: "Test Mimic".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(0),
            toughness: Some(0),
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::SelfRef,
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffect {
                    is_self: true,
                    kind: ReplacementKind::EntersAsCopy {
                        filter: Some(Filter::HasType(CardType::Creature)),
                        exceptions: Vec::new(),
                    },
                    condition: None,
                }),
            })],
            ..CardFace::default()
        },
    ));

    let cat = Arc::new(cat);
    let mut game = setup_game(cat);

    // Battlefield has a Colossus
    let col_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-colossus", PlayerId(1)),
        Qty::ONE,
        false,
        col_id,
    );

    // Seat 0 casts Mimic
    let mimic_stack_id = game.gen_group_id();
    let mimic_state = ObjectState::new_card("test-mimic", PlayerId(0));
    game.stack
        .push_top(Group::new(mimic_stack_id, Qty::ONE, mimic_state));

    game.resolve_top_of_stack();
    // The mimic's controller chooses what it copies (rule 614.12).
    match game.pending_request.clone() {
        Some(DecisionRequest::ChooseCopy { candidates, .. }) => {
            assert_eq!(candidates, vec![col_id]);
        }
        other => panic!("expected a copy choice, got {other:?}"),
    }
    game.submit(Decision::ChooseCopy {
        choice: Some(col_id),
    })
    .expect("choose copy");

    // Mimic entered and copied Colossus
    let mimic_bf: Vec<&Group> = game
        .battlefield
        .groups
        .iter()
        .filter(|g| {
            if let ObjectKind::Card(id) = &g.state.kind {
                id == "test-mimic"
            } else {
                false
            }
        })
        .collect();
    assert_eq!(mimic_bf.len(), 1);

    let chars = game.compute_characteristics(mimic_bf[0]);
    assert_eq!(chars.name, "Test Colossus");
    assert_eq!(chars.power, Some(8));
    assert_eq!(chars.toughness, Some(8));
    assert!(chars.keywords.contains(&KeywordId::Trample));
    assert_eq!(chars.controller, 0, "Mimic controller is seat 0");
}

/// "Copy target instant or sorcery spell. You may choose new targets for the copy"
#[test]
fn test_copy_spell_on_stack() {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-shock",
        CardFace {
            name: "Test Shock".to_string(),
            card_types: vec![CardType::Instant],
            abilities: vec![Ability::Spell(vec![Effect::DealDamage {
                target: mtg_ir::effect::Affected::Target(TargetSpec::new(
                    TargetFilter::AnyTarget,
                    1,
                )),
                amount: Value::Fixed(Qty::from(3)),
            }])],
            ..CardFace::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-echo",
        CardFace {
            name: "Test Echo".to_string(),
            card_types: vec![CardType::Instant],
            abilities: vec![Ability::Spell(vec![Effect::CopySpell {
                target: mtg_ir::effect::Affected::Target(TargetSpec::new(
                    TargetFilter::Spell(Filter::HasType(CardType::Instant)),
                    1,
                )),
                choose_new_targets: true,
            }])],
            ..CardFace::default()
        },
    ));

    let cat = Arc::new(cat);
    let mut game = setup_game(cat);

    // Seat 0 casts shock targeting seat 1
    let shock_id = game.gen_group_id();
    let mut shock_state = ObjectState::new_card("test-shock", PlayerId(0));
    shock_state.targets = vec![TargetChoice::Player(PlayerId(1))];
    game.stack
        .push_top(Group::new(shock_id, Qty::ONE, shock_state));

    // Seat 0 casts echo targeting the shock on the stack
    let echo_id = game.gen_group_id();
    let mut echo_state = ObjectState::new_card("test-echo", PlayerId(0));
    echo_state.targets = vec![TargetChoice::Object(shock_id)];
    game.stack
        .push_top(Group::new(echo_id, Qty::ONE, echo_state));

    // Resolve echo: creates a copy of shock on top of stack, and its controller may choose
    // new targets for the copy (rule 707.10c). Keeping the target is a choice too.
    game.resolve_top_of_stack();
    assert!(matches!(
        game.pending_request,
        Some(DecisionRequest::ChooseTargets { .. })
    ));
    game.submit(Decision::ChooseTargets {
        targets: vec![TargetChoice::Player(PlayerId(1))],
    })
    .expect("keep the target");
    assert_eq!(
        game.stack.runs.len(),
        2,
        "Stack has copy of shock and original shock"
    );

    let top = &game.stack.runs[0];
    assert!(top.state.is_copy, "Top spell is a copy");
    assert_eq!(top.state.targets, vec![TargetChoice::Player(PlayerId(1))]);

    // Resolve copy of shock: deals 3 damage to seat 1
    game.resolve_top_of_stack();
    assert_eq!(game.players[1].life, Qty::from(17));
    assert_eq!(game.stack.runs.len(), 1, "Only original shock remains");
    // Rule 704.5e: Copy of spell ceased to exist, not in graveyard
    assert_eq!(
        game.players[0]
            .graveyard
            .runs
            .iter()
            .filter(|g| {
                if let ObjectKind::Card(id) = &g.state.kind {
                    id == "test-shock"
                } else {
                    false
                }
            })
            .count(),
        0,
        "Copy did not enter graveyard"
    );

    // Resolve original shock: deals another 3 damage to seat 1
    game.resolve_top_of_stack();
    assert_eq!(game.players[1].life, Qty::from(14));
    assert!(game.stack.runs.is_empty());
    // Original shock is in graveyard
    assert_eq!(
        game.players[0]
            .graveyard
            .runs
            .iter()
            .filter(|g| {
                if let ObjectKind::Card(id) = &g.state.kind {
                    id == "test-shock"
                } else {
                    false
                }
            })
            .count(),
        1,
        "Original card is in graveyard"
    );
}

/// "Copy target activated or triggered ability. You may choose new targets for the copy"
#[test]
fn test_copy_ability_on_stack() {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-resonator",
        CardFace {
            name: "Test Resonator".to_string(),
            card_types: vec![CardType::Instant],
            abilities: vec![Ability::Spell(vec![Effect::CopyAbility {
                target: mtg_ir::effect::Affected::Target(TargetSpec::new(
                    TargetFilter::Ability(Filter::And(vec![])),
                    1,
                )),
                choose_new_targets: true,
            }])],
            ..CardFace::default()
        },
    ));

    let cat = Arc::new(cat);
    let mut game = setup_game(cat);

    // Put a triggered ability on the stack: gain 5 life
    let ab_id = game.gen_group_id();
    let ability = mtg_core::object::AbilityOnStack {
        source_group_id: GroupId(10),
        source_card_id: Some("test-life-source".to_string()),
        source_snapshot: None,
        ability_index: Some(0),
        ability: None,
        kind: mtg_core::object::AbilityKind::Triggered,
        controller: PlayerId(0),
        targets: Vec::new(),
        chosen_modes: Vec::new(),
        x_value: None,
        effects: vec![Effect::GainLife {
            amount: Value::Fixed(Qty::from(5)),
            player: PlayerRef::You,
        }],
        trigger_context: None,
        granter: None,
        copy_link: None,
    };
    game.stack.push_top(Group::new(
        ab_id,
        Qty::ONE,
        ObjectState::new_ability(ability, PlayerId(0)),
    ));

    // Cast and resolve resonator targeting the ability on the stack
    let res_id = game.gen_group_id();
    let mut res_state = ObjectState::new_card("test-resonator", PlayerId(0));
    res_state.targets = vec![TargetChoice::Object(ab_id)];
    game.stack.push_top(Group::new(res_id, Qty::ONE, res_state));

    game.resolve_top_of_stack();

    // Stack now has two ability instances
    assert_eq!(game.stack.runs.len(), 2);

    // Resolve first ability: +5 life
    game.resolve_top_of_stack();
    assert_eq!(game.players[0].life, Qty::from(25));

    // Resolve second ability: +5 life (total 30)
    game.resolve_top_of_stack();
    assert_eq!(game.players[0].life, Qty::from(30));
    assert!(game.stack.runs.is_empty());
}

/// M6 requirement: Copying a creature K times in one effect creates exactly one counted pile
/// of K tokens (not K individual groups).
#[test]
fn test_copy_creature_k_times_makes_one_counted_pile() {
    let mut cat = SimpleCatalog::new();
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
    cat.add(CardDef::from_face(
        "test-replicate",
        CardFace {
            name: "Test Replicate".to_string(),
            card_types: vec![CardType::Sorcery],
            abilities: vec![Ability::Spell(vec![Effect::CreateTokenCopy {
                target: TargetSpec::new(
                    TargetFilter::Permanent(Filter::HasType(CardType::Creature)),
                    1,
                ),
                count: Value::Fixed(Qty::from(5)),
                exceptions: Vec::new(),
                player: PlayerRef::You,
            }])],
            ..CardFace::default()
        },
    ));

    let cat = Arc::new(cat);
    let mut game = setup_game(cat);

    let bear_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-bear", PlayerId(0)),
        Qty::ONE,
        false,
        bear_id,
    );

    let rep_id = game.gen_group_id();
    let mut rep_state = ObjectState::new_card("test-replicate", PlayerId(0));
    rep_state.targets = vec![TargetChoice::Object(bear_id)];
    game.stack.push_top(Group::new(rep_id, Qty::ONE, rep_state));

    game.resolve_top_of_stack();

    // Verify battlefield groups:
    // 1 original bear (qty 1)
    // 1 token copy group with qty 5 (one counted pile!)
    let token_groups: Vec<_> = game
        .battlefield
        .groups
        .iter()
        .filter(|g| matches!(g.state.kind, ObjectKind::Token(_)))
        .collect();

    assert_eq!(
        token_groups.len(),
        1,
        "Creating K token copies in one effect must produce exactly one counted pile"
    );
    assert_eq!(token_groups[0].qty, Qty::from(5));

    let chars = game.compute_characteristics(token_groups[0]);
    assert_eq!(chars.name, "Test Bear");
    assert_eq!(chars.power, Some(2));
    assert_eq!(chars.toughness, Some(2));
}

/// Rules 707.2 and 613.2: a copy shows the art of what it copied, and when a later copy effect
/// applies, the art of that one. With no copy effect it shows its own art again.
#[test]
fn test_copy_shows_art_of_latest_copy_effect() {
    use mtg_core::ContinuousEffectRecord;
    use mtg_core::copy::ArtSource;

    let creature = |id: &str, name: &str| {
        CardDef::from_face(
            id,
            CardFace {
                name: name.to_string(),
                card_types: vec![CardType::Creature],
                power: Some(2),
                toughness: Some(2),
                ..CardFace::default()
            },
        )
    };
    let mut cat = SimpleCatalog::new();
    cat.add(creature("test-colossus", "Test Colossus"));
    cat.add(creature("test-bear", "Test Bear"));
    cat.add(CardDef::from_face(
        "test-mimic",
        CardFace {
            name: "Test Mimic".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(0),
            toughness: Some(0),
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::SelfRef,
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffect {
                    is_self: true,
                    kind: ReplacementKind::EntersAsCopy {
                        filter: Some(Filter::HasType(CardType::Creature)),
                        exceptions: Vec::new(),
                    },
                    condition: None,
                }),
            })],
            ..CardFace::default()
        },
    ));
    let mut game = setup_game(Arc::new(cat));
    let put = |game: &mut Game, card: &str| {
        let id = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card(card, PlayerId(1)),
            Qty::ONE,
            false,
            id,
        );
        id
    };
    let colossus = put(&mut game, "test-colossus");
    let bear = put(&mut game, "test-bear");

    let stack_id = game.gen_group_id();
    game.stack.push_top(Group::new(
        stack_id,
        Qty::ONE,
        ObjectState::new_card("test-mimic", PlayerId(0)),
    ));
    game.resolve_top_of_stack();
    game.submit(Decision::ChooseCopy {
        choice: Some(colossus),
    })
    .expect("choose copy");
    let mimic = game
        .battlefield
        .groups
        .iter()
        .find(|g| matches!(&g.state.kind, ObjectKind::Card(id) if id == "test-mimic"))
        .map(|g| g.id)
        .expect("mimic on the battlefield");

    let art_in_view = |game: &Game| {
        game.seat_view(0)
            .battlefield
            .iter()
            .find(|g| g.id == mimic)
            .and_then(|g| g.state.art_source.clone())
    };
    let card = |id: &str| ArtSource::Card {
        oracle_id: id.to_string(),
        face: 0,
    };
    assert_eq!(art_in_view(&game), Some(card("test-colossus")));
    // The full view (the Sandbox) carries the same art source.
    let full_art = game
        .full_view()
        .battlefield
        .iter()
        .find(|g| g.id == mimic)
        .and_then(|g| g.state.art_source.clone());
    assert_eq!(full_art, Some(card("test-colossus")));
    // The original shows its own art, so the view says nothing extra.
    assert_eq!(
        game.seat_view(0)
            .battlefield
            .iter()
            .find(|g| g.id == colossus)
            .and_then(|g| g.state.art_source.clone()),
        None
    );

    // A second copy effect with a later timestamp wins.
    let values = game.copiable_values_of(bear).expect("bear values");
    let effect_id = game.gen_effect_id();
    let timestamp = game.gen_timestamp();
    game.continuous_effects.push(ContinuousEffectRecord {
        id: effect_id,
        timestamp,
        source: mimic,
        controller: 0,
        duration: mtg_ir::continuous::EffectDuration::WhileSourceOnBattlefield,
        modification: ContinuousModification::Copy {
            values: Box::new(values),
            exceptions: Vec::new(),
        },
        filter: None,
        condition: None,
    });
    game.copy_art.push((effect_id, card("test-bear")));
    game.modify_battlefield_state(mimic, &Qty::ONE, |s| s.applied_effects.push(effect_id));
    game.bump_characteristics_generation();
    assert_eq!(art_in_view(&game), Some(card("test-bear")));

    // A copy of the copy shows what the copy shows.
    assert_eq!(
        game.art_source_of_object(mimic),
        Some(card("test-bear")),
        "a copy of the mimic copies the bear art"
    );

    // With no copy effect left, the permanent shows its own art again.
    game.continuous_effects.clear();
    game.bump_characteristics_generation();
    assert_eq!(art_in_view(&game), None);
    assert_eq!(game.art_source_of_object(mimic), Some(card("test-mimic")));

    // A face-down permanent shows no copied art.
    game.continuous_effects.push(ContinuousEffectRecord {
        id: effect_id,
        timestamp,
        source: mimic,
        controller: 0,
        duration: mtg_ir::continuous::EffectDuration::WhileSourceOnBattlefield,
        modification: ContinuousModification::Copy {
            values: Box::new(game.copiable_values_of(bear).expect("bear values")),
            exceptions: Vec::new(),
        },
        filter: None,
        condition: None,
    });
    game.modify_battlefield_state(mimic, &Qty::ONE, |s| s.face_down = true);
    game.bump_characteristics_generation();
    assert_eq!(art_in_view(&game), None);
    assert_eq!(game.art_source_of_object(mimic), None);
}

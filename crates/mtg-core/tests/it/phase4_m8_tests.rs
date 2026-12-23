use mtg_core::decision::{Decision, DecisionRequest};
use mtg_core::game::Game;
use mtg_core::object::{GroupId, ObjectState, PlayerId, TargetChoice};
use mtg_core::qty::Qty;
use mtg_core::{CardDef, FormatConfig, Phase, SimpleCatalog, Step};
use mtg_ir::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::mana::ManaCost;
use mtg_ir::mode::{Mode, ModeSelection, Modes};
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use std::sync::Arc;

fn make_test_game(cards: Vec<CardDef>) -> Game {
    let mut catalog = SimpleCatalog::new();
    for c in cards {
        catalog.add(c);
    }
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
        cat_arc,
    )
    .expect("game new");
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
fn test_modal_spell_choose_mode_and_resolve() {
    let modal_card = CardDef::from_face(
        "test-charm",
        CardFace {
            name: "Test Charm".to_string(),
            mana_cost: Some(ManaCost {
                generic: 1,
                blue: 1,
                ..Default::default()
            }),
            additional_costs: Vec::new(),
            alternative_costs: Vec::new(),
            card_types: vec![CardType::Instant],
            supertypes: Vec::new(),
            subtypes: Vec::new(),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            enchant_filter: None,
            keywords: Vec::new(),
            abilities: vec![Ability::Spell(vec![Effect::Modal(Modes {
                selection: ModeSelection::Exact(1),
                kicked_selection: None,
                allow_repeat: false,
                chooser: mtg_ir::mode::ModeChooser::Controller,
                modes: vec![
                    Mode {
                        description: "Deal 3 damage to target player".to_string(),
                        effects: vec![Effect::DealDamage {
                            target: mtg_ir::effect::Affected::Target(TargetSpec::single(
                                TargetFilter::Player,
                            )),
                            amount: Value::Fixed(Qty::from(3)),
                        }],
                        costs: Vec::new(),
                        pawprints: 0,
                    },
                    Mode {
                        description: "Gain 4 life".to_string(),
                        effects: vec![Effect::GainLife {
                            amount: Value::Fixed(Qty::from(4)),
                            player: PlayerRef::You,
                        }],
                        costs: Vec::new(),
                        pawprints: 0,
                    },
                ],
            })])],
            ability_texts: Vec::new(),
            rooms: Vec::new(),
        },
    );

    let mut game = make_test_game(vec![modal_card]);
    let gid = game.gen_group_id();
    game.players[0].hand.insert(
        ObjectState::new_card("test-charm", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        gid,
    );
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Blue, &Qty::from(2));

    game.advance();
    game.submit(Decision::CastSpell { group_id: gid })
        .expect("cast modal spell");

    match game.pending_request {
        Some(DecisionRequest::ChooseModes {
            min_modes,
            max_modes,
            ref modes,
            ..
        }) => {
            assert_eq!(min_modes, 1);
            assert_eq!(max_modes, 1);
            assert_eq!(modes.len(), 2);
        }
        ref other => panic!("expected ChooseModes, got {:?}", other),
    }

    game.submit(Decision::ChooseModes { modes: vec![1] })
        .expect("choose mode 1");

    assert_eq!(game.stack.len(), 1);

    pass_all_priority(&mut game);

    assert_eq!(game.players[0].life, Qty::from(24));
}

#[test]
fn test_x_cost_spell_mana_value_on_and_off_stack() {
    let x_card = CardDef::from_face(
        "test-fire",
        CardFace {
            name: "Test Fire".to_string(),
            mana_cost: Some(ManaCost {
                generic: 0,
                red: 1,
                x: 1,
                ..Default::default()
            }),
            additional_costs: Vec::new(),
            alternative_costs: Vec::new(),
            card_types: vec![CardType::Instant],
            supertypes: Vec::new(),
            subtypes: Vec::new(),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            enchant_filter: None,
            keywords: Vec::new(),
            abilities: vec![Ability::Spell(vec![Effect::DealDamage {
                target: mtg_ir::effect::Affected::Target(TargetSpec::single(TargetFilter::Player)),
                amount: Value::X,
            }])],
            ability_texts: Vec::new(),
            rooms: Vec::new(),
        },
    );

    let mut game = make_test_game(vec![x_card]);
    let gid = game.gen_group_id();
    game.players[0].hand.insert(
        ObjectState::new_card("test-fire", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        gid,
    );
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Red, &Qty::from(1));
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Colorless, &Qty::from(3));

    game.advance();
    game.submit(Decision::CastSpell { group_id: gid })
        .expect("cast x spell");

    match game.pending_request {
        Some(DecisionRequest::ChooseX { ref min, .. }) => {
            assert_eq!(*min, Qty::ZERO);
        }
        ref other => panic!("expected ChooseX, got {:?}", other),
    }

    game.submit(Decision::ChooseX {
        x_value: Qty::from(3),
    })
    .expect("choose X");

    match game.pending_request {
        Some(DecisionRequest::ChooseTargets { ref targets, .. }) => {
            assert_eq!(targets.len(), 1);
        }
        ref other => panic!("expected ChooseTargets, got {:?}", other),
    }

    game.submit(Decision::ChooseTargets {
        targets: vec![TargetChoice::Player(PlayerId(1))],
    })
    .expect("choose target");

    assert_eq!(game.stack.len(), 1);
    let stack_obj = &game.stack.top().unwrap();
    let mv_stack =
        game.get_object_property(&stack_obj.state, mtg_ir::obj_ref::ObjProperty::ManaValue);
    assert_eq!(mv_stack, 4);

    pass_all_priority(&mut game);

    assert_eq!(game.players[1].life, Qty::from(17));
}

#[test]
fn test_sacrifice_additional_cost() {
    let sac_card = CardDef::from_face(
        "test-bone-splinters",
        CardFace {
            name: "Test Bone Splinters".to_string(),
            mana_cost: Some(ManaCost {
                black: 1,
                ..Default::default()
            }),
            additional_costs: vec![Cost::Sacrifice {
                filter: Filter::HasType(CardType::Creature),
                count: Value::Fixed(Qty::ONE),
            }],
            alternative_costs: Vec::new(),
            card_types: vec![CardType::Sorcery],
            supertypes: Vec::new(),
            subtypes: Vec::new(),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            enchant_filter: None,
            keywords: Vec::new(),
            abilities: vec![Ability::Spell(vec![Effect::Destroy {
                target: mtg_ir::effect::Affected::Target(TargetSpec::single(
                    TargetFilter::Permanent(Filter::HasType(CardType::Creature)),
                )),
                cant_be_regenerated: false,
            }])],
            ability_texts: Vec::new(),
            rooms: Vec::new(),
        },
    );

    let creature_card = CardDef::from_face(
        "test-fodder",
        CardFace {
            name: "Test Fodder".to_string(),
            mana_cost: Some(ManaCost::EMPTY),
            additional_costs: Vec::new(),
            alternative_costs: Vec::new(),
            card_types: vec![CardType::Creature],
            supertypes: Vec::new(),
            subtypes: Vec::new(),
            power: Some(1),
            toughness: Some(1),
            loyalty: None,
            defense: None,
            enchant_filter: None,
            keywords: Vec::new(),
            abilities: Vec::new(),
            ability_texts: Vec::new(),
            rooms: Vec::new(),
        },
    );

    let mut game = make_test_game(vec![sac_card, creature_card]);
    let fodder_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-fodder", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        fodder_id,
    );

    let enemy_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-fodder", PlayerId(1)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        enemy_id,
    );

    let spell_id = game.gen_group_id();
    game.players[0].hand.insert(
        ObjectState::new_card("test-bone-splinters", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        spell_id,
    );
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Black, &Qty::ONE);

    game.advance();
    game.submit(Decision::CastSpell { group_id: spell_id })
        .expect("cast spell");

    game.submit(Decision::ChooseTargets {
        targets: vec![TargetChoice::Object(enemy_id)],
    })
    .expect("choose target");

    match game.pending_request {
        Some(DecisionRequest::ChooseSacrifice {
            ref count,
            ref options,
            ..
        }) => {
            assert_eq!(*count, Qty::ONE);
            assert!(options.iter().any(|(id, _)| *id == fodder_id));
        }
        ref other => panic!("expected ChooseSacrifice, got {:?}", other),
    }

    game.submit(Decision::ChooseSacrifice {
        choices: vec![(fodder_id, Qty::ONE)],
    })
    .expect("choose sacrifice");

    assert_eq!(game.players[0].graveyard.len(), 1);

    pass_all_priority(&mut game);

    assert!(game.battlefield.find(enemy_id).is_none());
}

#[test]
fn test_cost_reduction_and_increase_rule_601_2f() {
    let spell_card = CardDef::from_face(
        "test-spell",
        CardFace {
            name: "Test Spell".to_string(),
            mana_cost: Some(ManaCost {
                generic: 2,
                blue: 1,
                ..Default::default()
            }),
            additional_costs: Vec::new(),
            alternative_costs: Vec::new(),
            card_types: vec![CardType::Instant],
            supertypes: Vec::new(),
            subtypes: Vec::new(),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            enchant_filter: None,
            keywords: Vec::new(),
            abilities: vec![Ability::Spell(vec![Effect::GainLife {
                amount: Value::Fixed(Qty::from(2)),
                player: PlayerRef::You,
            }])],
            ability_texts: Vec::new(),
            rooms: Vec::new(),
        },
    );

    let game = make_test_game(vec![spell_card]);
    let base = ManaCost {
        generic: 2,
        blue: 1,
        ..Default::default()
    };

    let c0 = game.compute_spell_cost(0, &base, Some("test-spell"), 0, None);
    assert_eq!(c0.generic, 2);
    assert_eq!(c0.blue, 1);

    let mut game2 = game.clone();
    let eff_id = game2.gen_effect_id();
    game2
        .continuous_effects
        .push(mtg_core::continuous::ContinuousEffectRecord {
            id: eff_id,
            timestamp: 1,
            source: GroupId(1),
            controller: 0,
            duration: EffectDuration::UntilEndOfTurn,
            modification: ContinuousModification::CostReduction(ManaCost {
                generic: 1,
                ..Default::default()
            }),
            filter: mtg_core::EffectFilter::Matching(Filter::ControlledByPlayer(0)),
            condition: None,
        });
    let c1 = game2.compute_spell_cost(0, &base, Some("test-spell"), 0, None);
    assert_eq!(c1.generic, 1);
    assert_eq!(c1.blue, 1);

    let eff_id2 = game2.gen_effect_id();
    game2
        .continuous_effects
        .push(mtg_core::continuous::ContinuousEffectRecord {
            id: eff_id2,
            timestamp: 2,
            source: GroupId(2),
            controller: 0,
            duration: EffectDuration::UntilEndOfTurn,
            modification: ContinuousModification::CostIncrease(ManaCost {
                generic: 2,
                ..Default::default()
            }),
            filter: mtg_core::EffectFilter::Matching(Filter::ControlledByPlayer(0)),
            condition: None,
        });
    let c2 = game2.compute_spell_cost(0, &base, Some("test-spell"), 0, None);
    assert_eq!(c2.generic, 3);
    assert_eq!(c2.blue, 1);
}

#[test]
fn test_flashback_cast_from_graveyard_and_exile_on_resolution() {
    let flashback_card = CardDef::from_face(
        "test-think",
        CardFace {
            name: "Test Think".to_string(),
            mana_cost: Some(ManaCost {
                generic: 1,
                blue: 1,
                ..Default::default()
            }),
            additional_costs: Vec::new(),
            alternative_costs: Vec::new(),
            card_types: vec![CardType::Instant],
            supertypes: Vec::new(),
            subtypes: Vec::new(),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            enchant_filter: None,
            keywords: Vec::new(),
            abilities: vec![
                Ability::KeywordWith(mtg_ir::keyword::KeywordAbility {
                    kind: mtg_ir::KeywordId::Flashback,
                    quality: None,
                    value: None,
                    cost: vec![Cost::Mana(ManaCost {
                        generic: 2,
                        blue: 1,
                        ..Default::default()
                    })],
                }),
                Ability::Spell(vec![Effect::Draw {
                    count: Value::Fixed(Qty::ONE),
                    player: PlayerRef::You,
                }]),
            ],
            ability_texts: Vec::new(),
            rooms: Vec::new(),
        },
    );

    let mut game = make_test_game(vec![flashback_card]);
    let gid = game.gen_group_id();
    game.players[0]
        .graveyard
        .push_top(mtg_core::object::Group::new(
            gid,
            Qty::ONE,
            ObjectState::new_card("test-think", PlayerId(0)),
        ));
    let lib_id = game.gen_group_id();
    game.players[0]
        .library
        .push_top(mtg_core::object::Group::new(
            lib_id,
            Qty::ONE,
            ObjectState::new_card("test-think", PlayerId(0)),
        ));
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Blue, &Qty::ONE);
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Colorless, &Qty::from(2));

    let actions = game.legal_priority_actions(0);
    assert!(actions.contains(&mtg_core::decision::PriorityAction::CastSpell { group_id: gid }));

    game.advance();
    game.submit(Decision::CastSpell { group_id: gid })
        .expect("cast with flashback");

    assert_eq!(game.stack.len(), 1);
    assert_eq!(
        game.stack.top().unwrap().state.cast_for,
        Some(mtg_ir::KeywordId::Flashback)
    );

    pass_all_priority(&mut game);

    assert_eq!(game.players[0].graveyard.len(), 0);
    assert_eq!(game.exile.groups.len(), 1);
    assert_eq!(game.players[0].hand.groups.len(), 1);
}

#[test]
fn test_kicker_cast_choice_and_cost() {
    let kicker_card = CardDef::from_face(
        "test-burst",
        CardFace {
            name: "Test Burst".to_string(),
            mana_cost: Some(ManaCost {
                red: 1,
                ..Default::default()
            }),
            additional_costs: Vec::new(),
            alternative_costs: Vec::new(),
            card_types: vec![CardType::Instant],
            supertypes: Vec::new(),
            subtypes: Vec::new(),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            enchant_filter: None,
            keywords: Vec::new(),
            abilities: vec![
                Ability::KeywordWith(mtg_ir::keyword::KeywordAbility {
                    kind: mtg_ir::KeywordId::Kicker,
                    quality: None,
                    value: None,
                    cost: vec![Cost::Mana(ManaCost {
                        generic: 2,
                        ..Default::default()
                    })],
                }),
                Ability::Spell(vec![Effect::GainLife {
                    amount: Value::Fixed(Qty::from(2)),
                    player: PlayerRef::You,
                }]),
            ],
            ability_texts: Vec::new(),
            rooms: Vec::new(),
        },
    );

    let mut game = make_test_game(vec![kicker_card]);
    let gid = game.gen_group_id();
    game.players[0].hand.insert(
        ObjectState::new_card("test-burst", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        gid,
    );
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Red, &Qty::ONE);
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Colorless, &Qty::from(2));

    game.advance();
    game.submit(Decision::CastSpell { group_id: gid })
        .expect("cast spell");

    let req = game.advance();
    match req {
        DecisionRequest::ChooseOptionalCosts { options, .. } => {
            assert_eq!(options.len(), 1);
            assert_eq!(options[0].keyword, mtg_ir::KeywordId::Kicker);
            assert_eq!(options[0].max, 1);
            game.submit(Decision::ChooseOptionalCosts { times: vec![1] })
                .expect("choose to kick");
        }
        other => panic!("expected ChooseOptionalCosts request, got {other:?}"),
    }

    assert_eq!(game.stack.len(), 1);
    assert_eq!(game.stack.top().unwrap().state.times_kicked(), 1);
    assert_eq!(game.players[0].mana_pool.colorless, Qty::ZERO);
    assert_eq!(game.players[0].mana_pool.red, Qty::ZERO);
}

#[test]
fn test_alternative_cost_cast_choice_and_cost() {
    let alt_card = CardDef::from_face(
        "test-free-spell",
        CardFace {
            name: "Test Free Spell".to_string(),
            mana_cost: Some(ManaCost {
                generic: 3,
                blue: 2,
                ..Default::default()
            }),
            additional_costs: Vec::new(),
            alternative_costs: vec![Cost::Mana(ManaCost::default())],
            card_types: vec![CardType::Instant],
            supertypes: Vec::new(),
            subtypes: Vec::new(),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            enchant_filter: None,
            keywords: Vec::new(),
            abilities: vec![Ability::Spell(vec![Effect::GainLife {
                amount: Value::Fixed(Qty::from(3)),
                player: PlayerRef::You,
            }])],
            ability_texts: Vec::new(),
            rooms: Vec::new(),
        },
    );

    let mut game = make_test_game(vec![alt_card]);
    let gid = game.gen_group_id();
    game.players[0].hand.insert(
        ObjectState::new_card("test-free-spell", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        gid,
    );
    let actions = game.legal_priority_actions(0);
    assert!(actions.contains(&mtg_core::decision::PriorityAction::CastSpell { group_id: gid }));

    game.advance();
    game.submit(Decision::CastSpell { group_id: gid })
        .expect("cast spell");

    let req = game.advance();
    match req {
        DecisionRequest::ChooseFace { options, .. } => {
            assert_eq!(options.len(), 2);
            assert_eq!(options[0].name, "Test Free Spell");
            assert!(!options[0].is_alternative);
            assert_eq!(options[1].name, "Test Free Spell (Alternative)");
            assert!(options[1].is_alternative);
            assert_eq!(options[1].mana_cost, Some(ManaCost::default()));

            game.submit(Decision::ChooseFace { choice_index: 1 })
                .expect("choose alternative");
        }
        other => panic!("expected ChooseFace request, got {other:?}"),
    }

    assert_eq!(game.stack.len(), 1);
}

fn aura_with_flashback() -> CardDef {
    CardDef::from_face(
        "test-charm",
        CardFace {
            name: "Test Charm".to_string(),
            mana_cost: Some(ManaCost {
                white: 1,
                ..Default::default()
            }),
            additional_costs: Vec::new(),
            alternative_costs: Vec::new(),
            card_types: vec![CardType::Enchantment],
            supertypes: Vec::new(),
            subtypes: vec!["Aura".to_string()],
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            enchant_filter: None,
            keywords: Vec::new(),
            abilities: vec![Ability::KeywordWith(mtg_ir::keyword::KeywordAbility {
                kind: mtg_ir::KeywordId::Flashback,
                quality: None,
                value: None,
                cost: vec![Cost::Mana(ManaCost {
                    generic: 2,
                    white: 1,
                    ..Default::default()
                })],
            })],
            ability_texts: Vec::new(),
            rooms: Vec::new(),
        },
    )
}

fn resolve_aura_whose_target_is_gone(prepare: impl Fn(&mut ObjectState)) -> Game {
    let mut game = make_test_game(vec![aura_with_flashback()]);
    let gid = game.gen_group_id();
    let mut state = ObjectState::new_card("test-charm", PlayerId(0));
    state.targets = vec![TargetChoice::Object(GroupId(999))];
    prepare(&mut state);
    game.stack
        .push_top(mtg_core::object::Group::new(gid, Qty::ONE, state));
    game.resolve_top_of_stack();
    game
}

#[test]
fn a_flashback_aura_whose_target_is_gone_is_exiled() {
    let game = resolve_aura_whose_target_is_gone(|state| {
        state.cast_for = Some(mtg_ir::KeywordId::Flashback)
    });
    assert!(game.stack.is_empty());
    assert!(game.players[0].graveyard.is_empty());
    assert_eq!(game.exile.groups.len(), 1);
}

#[test]
fn a_copy_of_an_aura_whose_target_is_gone_ceases_to_exist() {
    let game = resolve_aura_whose_target_is_gone(|state| state.is_copy = true);
    assert!(game.stack.is_empty());
    assert!(game.players[0].graveyard.is_empty());
    assert!(game.exile.groups.is_empty());
}

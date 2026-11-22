//! Regression tests for rules the engine got wrong in test games. Every card here is invented.

use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, GameStage, Group, GroupId,
    ObjectState, Phase, PlayerId, Qty, SimpleCatalog, Step, TargetChoice,
};
use mtg_ir::card_face::CardFace;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::mode::{Mode, ModeSelection, Modes};
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{EventPattern, Trigger};
use mtg_ir::{Ability, TriggeredAbility};
use std::sync::Arc;

fn new_game(catalog: SimpleCatalog, max_hand: usize) -> Game {
    let config = FormatConfig {
        player_count: 2,
        starting_life: Qty::from(20),
        starting_hand_size: 0,
        max_hand_size: max_hand,
    };
    let mut game = Game::new(config, vec![vec![], vec![]], 7, Arc::new(catalog)).expect("game new");
    game.stage = GameStage::Play;
    game.turn_number = 1;
    game.phase = Phase::PreCombatMain;
    game.step = Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);
    game
}

fn put_on_battlefield(game: &mut Game, card: &str, seat: usize) -> GroupId {
    let id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card(card, PlayerId(seat)),
        Qty::ONE,
        false,
        id,
    );
    id
}

fn put_in_hand(game: &mut Game, card: &str, seat: usize) -> GroupId {
    let id = game.gen_group_id();
    game.players[seat].hand.insert(
        ObjectState::new_card(card, PlayerId(seat)),
        Qty::ONE,
        false,
        id,
    );
    id
}

/// Passes priority until the request is not a plain priority request or `limit` passes happened.
fn pass_until_stack_empty(game: &mut Game) {
    for _ in 0..40 {
        let req = game.advance();
        match req {
            DecisionRequest::Priority { .. } => {
                game.submit(Decision::PassPriority).expect("pass");
            }
            _ => return,
        }
        if game.stack.runs.is_empty() && game.pending_triggers.is_empty() {
            let _ = game.advance();
            return;
        }
    }
}

fn gain_life_trigger(chapter: u32, amount: i64) -> Ability {
    Ability::Triggered(TriggeredAbility {
        trigger: Trigger::Event {
            event: EventPattern::SagaChapter {
                saga: Filter::SelfRef,
                chapter: Some(chapter),
            },
            one_or_more: false,
        },
        effects: vec![Effect::GainLife {
            amount: Value::Fixed(Qty::from(amount)),
            player: PlayerRef::You,
        }],
        optional: false,
        intervening_if: None,
        limit: None,
    })
}

/// 714.4: the saga is sacrificed only after its last chapter ability has left the stack.
#[test]
fn rule_714_final_chapter_resolves_before_the_saga_is_sacrificed() {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-saga",
        CardFace {
            name: "Test Saga".into(),
            card_types: vec![CardType::Enchantment],
            subtypes: vec!["Saga".into()],
            abilities: vec![
                gain_life_trigger(1, 1),
                gain_life_trigger(2, 2),
                gain_life_trigger(3, 3),
            ],
            ..Default::default()
        },
    ));
    let mut game = new_game(cat, 7);
    let saga = game.gen_group_id();
    let mut state = ObjectState::new_card("test-saga", PlayerId(0));
    state
        .counters
        .insert(mtg_ir::obj_ref::CounterKind::Lore, Qty::from(2));
    game.battlefield.insert(state, Qty::ONE, false, saga);

    game.advance_sagas();
    // State-based actions run before the chapter ability is put on the stack.
    let _ = game.advance();
    pass_until_stack_empty(&mut game);

    assert_eq!(game.players[0].life, Qty::from(23), "chapter III resolved");
    assert!(
        game.battlefield.find(saga).is_none(),
        "the saga is sacrificed after"
    );
    assert_eq!(game.players[0].graveyard.total_count(), Qty::ONE);
}

/// 605.1a, 606: a loyalty ability is not a mana ability, even when it adds mana.
#[test]
fn rule_606_loyalty_ability_that_adds_mana_is_activatable() {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-walker",
        CardFace {
            name: "Test Walker".into(),
            card_types: vec![CardType::Planeswalker],
            loyalty: Some(5),
            abilities: vec![Ability::Activated {
                costs: vec![Cost::Loyalty(-1)],
                effects: vec![Effect::AddMana {
                    player: PlayerRef::You,
                    mana: ManaProduction::Fixed(ManaCost {
                        red: 2,
                        ..ManaCost::default()
                    }),
                }],
                is_mana_ability: true,
                restrictions: vec![],
            }],
            ..Default::default()
        },
    ));
    let mut game = new_game(cat, 7);
    let walker = game.gen_group_id();
    let mut state = ObjectState::new_card("test-walker", PlayerId(0));
    state
        .counters
        .insert(mtg_ir::obj_ref::CounterKind::Loyalty, Qty::from(5));
    game.battlefield.insert(state, Qty::ONE, false, walker);

    let req = game.advance();
    let DecisionRequest::Priority { actions, .. } = req else {
        panic!("expected priority");
    };
    assert!(
        actions.iter().any(|a| matches!(
            a,
            mtg_core::decision::PriorityAction::ActivateAbility { group_id, .. } if *group_id == walker
        )),
        "the loyalty ability is offered"
    );
    game.submit(Decision::ActivateAbility {
        group_id: walker,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .expect("activate");
    // It uses the stack: nothing is in the pool until it resolves.
    assert_eq!(game.stack.runs.len(), 1);
    pass_until_stack_empty(&mut game);
    assert_eq!(
        game.battlefield.find(walker).and_then(|g| g
            .state
            .counters
            .get(&mtg_ir::obj_ref::CounterKind::Loyalty)
            .cloned()),
        Some(Qty::from(4))
    );
}

/// 402.2: the maximum hand size comes from the game configuration.
#[test]
fn rule_402_maximum_hand_size_comes_from_the_config() {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-card",
        CardFace {
            name: "Test Card".into(),
            card_types: vec![CardType::Sorcery],
            ..Default::default()
        },
    ));
    let mut game = new_game(cat, 9);
    game.step = Step::Cleanup;
    for _ in 0..9 {
        let id = game.gen_group_id();
        game.players[0].hand.insert(
            ObjectState::new_card("test-card", PlayerId(0)),
            Qty::ONE,
            true,
            id,
        );
    }
    let req = game.advance();
    assert!(
        !matches!(req, DecisionRequest::DiscardToHandSize { .. }),
        "nine cards fit a maximum of nine"
    );

    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-card",
        CardFace {
            name: "Test Card".into(),
            card_types: vec![CardType::Sorcery],
            ..Default::default()
        },
    ));
    let mut game = new_game(cat, 5);
    game.step = Step::Cleanup;
    for _ in 0..9 {
        let id = game.gen_group_id();
        game.players[0].hand.insert(
            ObjectState::new_card("test-card", PlayerId(0)),
            Qty::ONE,
            true,
            id,
        );
    }
    match game.advance() {
        DecisionRequest::DiscardToHandSize { count, .. } => assert_eq!(count, 4),
        other => panic!("expected a discard request, got {other:?}"),
    }
}

fn modal_catalog() -> SimpleCatalog {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-bear",
        CardFace {
            name: "Test Bear".into(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            ..Default::default()
        },
    ));
    let creature_spec =
        TargetSpec::single(TargetFilter::Permanent(Filter::HasType(CardType::Creature)));
    cat.add(CardDef::from_face(
        "test-charm",
        CardFace {
            name: "Test Charm".into(),
            card_types: vec![CardType::Instant],
            mana_cost: Some(ManaCost::default()),
            abilities: vec![Ability::Spell(vec![Effect::Modal(Modes {
                selection: ModeSelection::Exact(1),
                modes: vec![
                    Mode {
                        description: "Destroy target creature.".into(),
                        effects: vec![Effect::Destroy {
                            target: Affected::Target(creature_spec.clone()),
                        }],
                        targets: vec![creature_spec],
                    },
                    Mode {
                        description: "You gain 3 life.".into(),
                        effects: vec![Effect::GainLife {
                            amount: Value::Fixed(Qty::from(3)),
                            player: PlayerRef::You,
                        }],
                        targets: vec![],
                    },
                ],
            })])],
            ..Default::default()
        },
    ));
    cat
}

/// 700.2a, 601.2c: a mode with no legal target cannot be chosen, and no target request that
/// nobody can answer is sent.
#[test]
fn rule_700_2a_mode_without_legal_target_is_not_choosable() {
    let mut game = new_game(modal_catalog(), 7);
    let charm = put_in_hand(&mut game, "test-charm", 0);
    game.submit_priority_cast(charm);
    let req = game.advance();
    let DecisionRequest::ChooseModes { legal_modes, .. } = req else {
        panic!("expected modes, got {req:?}");
    };
    assert_eq!(legal_modes, vec![1]);
    assert!(
        game.submit(Decision::ChooseModes { modes: vec![0] })
            .is_err()
    );
    game.submit(Decision::ChooseModes { modes: vec![1] })
        .expect("the life mode");
    pass_until_stack_empty(&mut game);
    assert_eq!(game.players[0].life, Qty::from(23));
}

#[test]
fn rule_700_2a_with_a_creature_both_modes_are_choosable() {
    let mut game = new_game(modal_catalog(), 7);
    put_on_battlefield(&mut game, "test-bear", 1);
    let charm = put_in_hand(&mut game, "test-charm", 0);
    game.submit_priority_cast(charm);
    let DecisionRequest::ChooseModes { legal_modes, .. } = game.advance() else {
        panic!("expected modes");
    };
    assert_eq!(legal_modes, vec![0, 1]);
}

/// 115.1d: a spell that asks for two targets gets two target slots.
#[test]
fn rule_115_two_target_spec_makes_two_slots() {
    let slots = TargetSpec::into_slots(vec![
        TargetSpec::new(TargetFilter::Permanent(Filter::HasType(CardType::Land)), 2),
        TargetSpec::single(TargetFilter::Player),
    ]);
    assert_eq!(slots.len(), 3);
    assert!(slots.iter().all(|s| s.count == 1));
}

/// 701.21: sacrifice effect for "sacrifice this token" style abilities.
#[test]
fn rule_701_21_sacrifice_effect_sacrifices_the_source() {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-pet",
        CardFace {
            name: "Test Pet".into(),
            card_types: vec![CardType::Creature],
            power: Some(1),
            toughness: Some(1),
            abilities: vec![Ability::Activated {
                costs: vec![],
                effects: vec![Effect::Sacrifice {
                    target: Affected::Filtered(Filter::SelfRef),
                }],
                is_mana_ability: false,
                restrictions: vec![],
            }],
            ..Default::default()
        },
    ));
    let mut game = new_game(cat, 7);
    let pet = put_on_battlefield(&mut game, "test-pet", 0);
    let other = put_on_battlefield(&mut game, "test-pet", 0);
    let _ = game.advance();
    // The two pets form one pile, so only one is activated.
    let target = game.battlefield.groups.iter().map(|g| g.id).next().unwrap();
    let _ = (pet, other);
    game.submit(Decision::ActivateAbility {
        group_id: target,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .expect("activate");
    pass_until_stack_empty(&mut game);
    assert_eq!(game.players[0].graveyard.total_count(), Qty::ONE);
    let left = game
        .battlefield
        .groups
        .iter()
        .fold(Qty::ZERO, |acc, g| acc + &g.qty);
    assert_eq!(left, Qty::ONE);
}

#[allow(dead_code)]
fn unused(_: &Group, _: TargetChoice) {}

trait CastExt {
    fn submit_priority_cast(&mut self, group: GroupId);
}

impl CastExt for Game {
    fn submit_priority_cast(&mut self, group: GroupId) {
        let _ = self.advance();
        self.submit(Decision::CastSpell { group_id: group })
            .expect("cast");
    }
}

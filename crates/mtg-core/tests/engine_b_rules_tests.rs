//! Regression tests for rules the engine got wrong in test games. Every card here is invented.

use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, GameStage, Group, GroupId,
    ObjectState, Phase, PlayerId, Qty, SimpleCatalog, Step, TargetChoice,
};
use mtg_ir::CardLayout;
use mtg_ir::card_face::CardFace;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::mana::{ManaColor, ManaCost};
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
        ..Default::default()
    };
    let mut game = Game::new(
        config,
        mtg_core::SeatDeck::from_mains(vec![vec![], vec![]]),
        7,
        Arc::new(catalog),
    )
    .expect("game new");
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
                kicked_selection: None,
                allow_repeat: false,
                chooser: mtg_ir::mode::ModeChooser::Controller,
                modes: vec![
                    Mode {
                        description: "Destroy target creature.".into(),
                        effects: vec![Effect::Destroy {
                            target: Affected::Target(creature_spec.clone()),
                        }],
                        targets: vec![creature_spec],
                        costs: Vec::new(),
                        pawprints: 0,
                    },
                    Mode {
                        description: "You gain 3 life.".into(),
                        effects: vec![Effect::GainLife {
                            amount: Value::Fixed(Qty::from(3)),
                            player: PlayerRef::You,
                        }],
                        targets: vec![],
                        costs: Vec::new(),
                        pawprints: 0,
                    },
                ],
            })])],
            ..Default::default()
        },
    ));
    cat
}

fn kicker_modal_catalog() -> SimpleCatalog {
    let mut cat = SimpleCatalog::new();
    let mode = |text: &str, life: i64| Mode {
        description: text.into(),
        effects: vec![Effect::GainLife {
            amount: Value::Fixed(Qty::from(life)),
            player: PlayerRef::You,
        }],
        targets: vec![],
        costs: Vec::new(),
        pawprints: 0,
    };
    cat.add(CardDef::from_face(
        "test-inscription",
        CardFace {
            name: "Test Inscription".into(),
            card_types: vec![CardType::Instant],
            mana_cost: Some(ManaCost::default()),
            additional_costs: vec![Cost::Kicker(ManaCost::default())],
            abilities: vec![Ability::Spell(vec![Effect::Modal(Modes {
                selection: ModeSelection::Exact(1),
                kicked_selection: Some(ModeSelection::AnyNumber),
                allow_repeat: false,
                chooser: mtg_ir::mode::ModeChooser::Controller,
                modes: vec![mode("You gain 1 life.", 1), mode("You gain 2 life.", 2)],
            })])],
            ..Default::default()
        },
    ));
    cat
}

/// 700.2, 702.33, 601.2b: a kicked spell chooses any number of modes, an unkicked one exactly one.
#[test]
fn rule_702_33_kicked_spell_uses_its_own_mode_count() {
    for (choice, min, max, accepts_none, accepts_both) in [
        (0usize, 1usize, 1usize, false, false),
        (1, 0, 2, true, true),
    ] {
        let mut game = new_game(kicker_modal_catalog(), 7);
        let card = put_in_hand(&mut game, "test-inscription", 0);
        game.submit_priority_cast(card);
        let mut req = game.advance();
        if let DecisionRequest::ChooseFace { .. } = req {
            game.submit(Decision::ChooseFace {
                choice_index: choice,
            })
            .expect("choose kicker");
            req = game.advance();
        }
        let DecisionRequest::ChooseModes {
            min_modes,
            max_modes,
            ..
        } = req
        else {
            panic!("expected modes, got {req:?}");
        };
        assert_eq!((min_modes, max_modes), (min, max));
        assert_eq!(
            game.submit(Decision::ChooseModes { modes: vec![0, 1] })
                .is_ok(),
            accepts_both
        );
        if !accepts_both {
            assert_eq!(
                game.submit(Decision::ChooseModes { modes: vec![] }).is_ok(),
                accepts_none
            );
        }
    }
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
    // The two land slots answer one use of the word "target", the player slot another.
    assert_eq!(TargetSpec::slot_groups(&slots), vec![0, 0, 1]);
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

fn counter_of(game: &Game, gid: GroupId, kind: mtg_ir::obj_ref::CounterKind) -> Qty {
    game.battlefield
        .find(gid)
        .and_then(|g| g.state.counters.get(&kind).cloned())
        .unwrap_or(Qty::ZERO)
}

fn bear_catalog() -> SimpleCatalog {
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
    cat
}

/// 122.1c: a shield counter is removed instead of the permanent being dealt damage.
#[test]
fn rule_122_1c_shield_counter_prevents_damage_once() {
    use mtg_ir::obj_ref::CounterKind;
    let mut game = new_game(bear_catalog(), 7);
    let bear = game.gen_group_id();
    let mut state = ObjectState::new_card("test-bear", PlayerId(0));
    state.counters.insert(CounterKind::Shield, Qty::ONE);
    game.battlefield.insert(state, Qty::ONE, false, bear);
    let hit = |game: &mut Game, gid: GroupId| {
        game.apply_and_execute_event(mtg_core::PendingEvent::Damage {
            source: gid,
            target: TargetChoice::Object(gid),
            amount: Qty::from(3),
            is_combat: false,
            qty: mtg_core::Qty::ONE,
        });
    };
    hit(&mut game, bear);
    let group = game.battlefield.find(bear).expect("survives");
    assert_eq!(group.state.marked_damage, 0);
    assert_eq!(counter_of(&game, bear, CounterKind::Shield), Qty::ZERO);
    let id = game.battlefield.groups[0].id;
    hit(&mut game, id);
    let _ = game.check_state_based_actions();
    assert!(
        game.battlefield.groups.is_empty(),
        "dies once the shield is gone"
    );
}

/// 122.1c: a shield counter is also removed instead of the permanent being destroyed.
#[test]
fn rule_122_1c_shield_counter_replaces_destroy() {
    use mtg_ir::obj_ref::CounterKind;
    let mut cat = bear_catalog();
    cat.add(CardDef::from_face(
        "test-smite",
        CardFace {
            name: "Test Smite".into(),
            card_types: vec![CardType::Sorcery],
            abilities: vec![Ability::Spell(vec![Effect::Destroy {
                target: Affected::Filtered(Filter::HasType(CardType::Creature)),
            }])],
            ..Default::default()
        },
    ));
    let mut game = new_game(cat, 7);
    let bear = game.gen_group_id();
    let mut state = ObjectState::new_card("test-bear", PlayerId(1));
    state.counters.insert(CounterKind::Shield, Qty::ONE);
    game.battlefield.insert(state, Qty::ONE, false, bear);
    let smite = game.gen_group_id();
    game.stack.push_top(Group::new(
        smite,
        Qty::ONE,
        ObjectState::new_card("test-smite", PlayerId(0)),
    ));
    game.resolve_top_of_stack();
    assert_eq!(
        game.battlefield.groups.len(),
        1,
        "the shield was used up instead"
    );
    let id = game.battlefield.groups[0].id;
    assert_eq!(counter_of(&game, id, CounterKind::Shield), Qty::ZERO);
}

/// 122.1d: a stun counter is removed instead of untapping.
#[test]
fn rule_122_1d_stun_counter_replaces_untap() {
    use mtg_ir::obj_ref::CounterKind;
    let mut game = new_game(bear_catalog(), 7);
    let bear = game.gen_group_id();
    let mut state = ObjectState::new_card("test-bear", PlayerId(0));
    state.tapped = true;
    state.counters.insert(CounterKind::Stun, Qty::ONE);
    game.battlefield.insert(state, Qty::ONE, false, bear);

    game.step = Step::Untap;
    game.phase = Phase::Beginning;
    let _ = game.advance();
    let group = &game.battlefield.groups[0];
    assert!(group.state.tapped, "stays tapped");
    assert_eq!(counter_of(&game, group.id, CounterKind::Stun), Qty::ZERO);

    game.step = Step::Untap;
    game.phase = Phase::Beginning;
    game.pending_request = None;
    let _ = game.advance();
    assert!(
        !game.battlefield.groups[0].state.tapped,
        "untaps the next time"
    );
}

/// 614.1c: a permanent that enters with a counter for each other spell cast this turn.
#[test]
fn rule_614_1c_enters_with_counters_for_each_other_spell() {
    use mtg_ir::obj_ref::CounterKind;
    use mtg_ir::replacement::{ReplacementEffect, ReplacementKind};
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-storm",
        CardFace {
            name: "Test Storm".into(),
            card_types: vec![CardType::Creature],
            power: Some(0),
            toughness: Some(0),
            abilities: vec![Ability::Static(mtg_ir::StaticAbility {
                filter: Filter::SelfRef,
                modifications: vec![],
                condition: None,
                replacement: Some(ReplacementEffect {
                    is_self: true,
                    condition: None,
                    kind: ReplacementKind::EntersWithCounters {
                        filter: None,
                        counter: CounterKind::P1P1,
                        count: Value::OtherSpellsCastThisTurn,
                    },
                }),
            })],
            ..Default::default()
        },
    ));
    let mut game = new_game(cat, 7);
    // Two other spells and the creature spell itself were cast this turn.
    game.players[0].spells_cast_this_turn = 3;
    let spell = game.gen_group_id();
    game.stack.push_top(Group::new(
        spell,
        Qty::ONE,
        ObjectState::new_card("test-storm", PlayerId(0)),
    ));
    game.resolve_top_of_stack();
    let id = game.battlefield.groups[0].id;
    assert_eq!(counter_of(&game, id, CounterKind::P1P1), Qty::from(2));
}

fn mimic_catalog() -> SimpleCatalog {
    use mtg_ir::replacement::{ReplacementEffect, ReplacementKind};
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-drake",
        CardFace {
            name: "Test Drake".into(),
            card_types: vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Event {
                    event: EventPattern::ZoneChange {
                        filter: Filter::SelfRef,
                        from: None,
                        to: Some(mtg_ir::zone::ZoneKind::Battlefield),
                    },
                    one_or_more: false,
                },
                effects: vec![Effect::GainLife {
                    amount: Value::Fixed(Qty::from(4)),
                    player: PlayerRef::You,
                }],
                optional: false,
                intervening_if: None,
                limit: None,
            })],
            ..Default::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-mimic",
        CardFace {
            name: "Test Mimic".into(),
            card_types: vec![CardType::Creature],
            power: Some(1),
            toughness: Some(1),
            abilities: vec![Ability::Static(mtg_ir::StaticAbility {
                filter: Filter::SelfRef,
                modifications: vec![],
                condition: None,
                replacement: Some(ReplacementEffect {
                    is_self: true,
                    condition: None,
                    kind: ReplacementKind::EntersAsCopy {
                        filter: Some(Filter::HasType(CardType::Creature)),
                        exceptions: vec![],
                    },
                }),
            })],
            ..Default::default()
        },
    ));
    cat
}

fn cast_mimic(game: &mut Game) {
    let spell = game.gen_group_id();
    game.stack.push_top(Group::new(
        spell,
        Qty::ONE,
        ObjectState::new_card("test-mimic", PlayerId(0)),
    ));
    game.resolve_top_of_stack();
}

/// 614.12, 603.6a: a copy has the abilities of what it copies, so an enters trigger fires.
#[test]
fn rule_614_12_copy_has_the_copied_enters_trigger() {
    let mut game = new_game(mimic_catalog(), 7);
    let drake = put_on_battlefield(&mut game, "test-drake", 1);
    cast_mimic(&mut game);
    game.submit(Decision::ChooseCopy {
        choice: Some(drake),
    })
    .expect("copy the drake");
    pass_until_stack_empty(&mut game);
    assert_eq!(game.players[0].life, Qty::from(24));
}

/// 614.12: "you may" enter as a copy, so the player can decline.
#[test]
fn rule_614_12_the_player_may_decline_to_copy() {
    let mut game = new_game(mimic_catalog(), 7);
    put_on_battlefield(&mut game, "test-drake", 1);
    cast_mimic(&mut game);
    game.submit(Decision::ChooseCopy { choice: None })
        .expect("decline");
    pass_until_stack_empty(&mut game);
    assert_eq!(game.players[0].life, Qty::from(20));
    let mimic = game
        .battlefield
        .groups
        .iter()
        .find(|g| g.state.controller == PlayerId(0))
        .unwrap();
    assert_eq!(game.compute_characteristics(mimic).name, "Test Mimic");
}

fn discount_catalog() -> SimpleCatalog {
    use mtg_ir::continuous::ContinuousModification;
    use mtg_ir::trigger::Condition;
    let mut cat = bear_catalog();
    cat.add(CardDef::from_face(
        "test-van",
        CardFace {
            name: "Test Van".into(),
            card_types: vec![CardType::Artifact],
            subtypes: vec!["Vehicle".into()],
            ..Default::default()
        },
    ));
    // Costs {2} less if you control a Vehicle.
    cat.add(CardDef::from_face(
        "test-toss",
        CardFace {
            name: "Test Toss".into(),
            card_types: vec![CardType::Sorcery],
            mana_cost: Some(ManaCost {
                generic: 2,
                red: 2,
                ..ManaCost::default()
            }),
            abilities: vec![Ability::Static(mtg_ir::StaticAbility {
                filter: Filter::SelfRef,
                modifications: vec![ContinuousModification::CostReduction(ManaCost {
                    generic: 2,
                    ..ManaCost::default()
                })],
                condition: Some(Condition::YouControl(Filter::HasSubtype("Vehicle".into()))),
                replacement: None,
            })],
            ..Default::default()
        },
    ));
    // Costs {2} less if it targets an attacking creature.
    cat.add(CardDef::from_face(
        "test-ambush",
        CardFace {
            name: "Test Ambush".into(),
            card_types: vec![CardType::Instant],
            mana_cost: Some(ManaCost {
                generic: 2,
                blue: 1,
                ..ManaCost::default()
            }),
            abilities: vec![
                Ability::Static(mtg_ir::StaticAbility {
                    filter: Filter::SelfRef,
                    modifications: vec![ContinuousModification::CostReduction(ManaCost {
                        generic: 2,
                        ..ManaCost::default()
                    })],
                    condition: Some(Condition::TargetsMatch(Filter::Attacking)),
                    replacement: None,
                }),
                Ability::Spell(vec![Effect::Tap {
                    target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                        Filter::HasType(CardType::Creature),
                    ))),
                }]),
            ],
            ..Default::default()
        },
    ));
    cat
}

/// 601.2f: "this spell costs {2} less to cast if you control a Vehicle".
#[test]
fn rule_601_2f_spell_cost_reduction_with_a_condition() {
    let mut game = new_game(discount_catalog(), 7);
    let base = ManaCost {
        generic: 2,
        red: 2,
        ..ManaCost::default()
    };
    let without = game.compute_spell_cost(0, &base, Some("test-toss"), 0, None);
    assert_eq!(without.generic, 2);
    put_on_battlefield(&mut game, "test-van", 0);
    let with = game.compute_spell_cost(0, &base, Some("test-toss"), 0, None);
    assert_eq!(with.generic, 0);
    assert_eq!(with.red, 2);
    // A Vehicle the opponent controls does not count.
    let mut game = new_game(discount_catalog(), 7);
    put_on_battlefield(&mut game, "test-van", 1);
    let other = game.compute_spell_cost(0, &base, Some("test-toss"), 0, None);
    assert_eq!(other.generic, 2);
}

/// 601.2f: the cost reduction that depends on the spell's targets uses the chosen ones.
#[test]
fn rule_601_2f_cost_reduction_if_it_targets_an_attacking_creature() {
    let mut game = new_game(discount_catalog(), 7);
    let idle = put_on_battlefield(&mut game, "test-bear", 1);
    let base = ManaCost {
        generic: 2,
        blue: 1,
        ..ManaCost::default()
    };
    let cost = |game: &Game, gid: GroupId| {
        game.compute_spell_cost_for(
            0,
            &base,
            Some("test-ambush"),
            0,
            None,
            Some(&[TargetChoice::Object(gid)]),
        )
    };
    assert_eq!(cost(&game, idle).generic, 2);
    game.battlefield.find_mut(idle).unwrap().state.attacking =
        Some(mtg_core::combat::AttackTarget::Player(0));
    game.bump_characteristics_generation();
    assert_eq!(cost(&game, idle).generic, 0);
}

/// 205.3m: an object that is every creature type has any creature subtype.
#[test]
fn rule_205_3m_every_creature_type_matches_any_subtype_filter() {
    use mtg_ir::continuous::{ContinuousModification, EffectDuration};
    let mut game = new_game(bear_catalog(), 7);
    let bear = put_on_battlefield(&mut game, "test-bear", 0);
    let elf = Filter::HasSubtype("Elf".into());
    let group = game.battlefield.find(bear).unwrap().clone();
    assert!(!game.matches_filter_static(&group, &elf, 0));
    let id = game.gen_effect_id();
    let timestamp = game.gen_timestamp();
    game.continuous_effects
        .push(mtg_core::ContinuousEffectRecord {
            id,
            timestamp,
            source: bear,
            controller: 0,
            duration: EffectDuration::UntilEndOfTurn,
            modification: ContinuousModification::AddAllCreatureTypes,
            filter: None,
            condition: None,
        });
    game.modify_battlefield_state(bear, &Qty::ONE, |s| s.applied_effects.push(id));
    let group = game.battlefield.groups[0].clone();
    assert!(game.matches_filter_static(&group, &elf, 0));
}

/// 603.2: a spell that copies "target triggered ability" cannot target an activated ability.
#[test]
fn rule_603_resonator_filter_only_finds_triggered_abilities() {
    use mtg_core::object::{AbilityKind, AbilityOnStack};
    let mut game = new_game(bear_catalog(), 7);
    let mut put = |kind: AbilityKind| {
        let id = game.gen_group_id();
        let ability = AbilityOnStack {
            source_group_id: GroupId(1),
            source_card_id: None,
            source_snapshot: None,
            ability_index: Some(0),
            ability: None,
            kind,
            controller: PlayerId(0),
            targets: Vec::new(),
            chosen_modes: Vec::new(),
            x_value: None,
            effects: vec![],
            trigger_context: None,
            granter: None,
            copy_link: None,
        };
        game.stack.push_top(Group::new(
            id,
            Qty::ONE,
            ObjectState::new_ability(ability, PlayerId(0)),
        ));
        id
    };
    let activated = put(AbilityKind::Activated);
    let triggered = put(AbilityKind::Triggered);
    let choices = game.get_legal_target_choices(
        0,
        &TargetFilter::Ability(Filter::And(vec![Filter::TriggeredAbility])),
    );
    assert_eq!(choices, vec![TargetChoice::Object(triggered)]);
    assert!(!choices.contains(&TargetChoice::Object(activated)));
}

/// 733: a recorded loop still repeats when the objects of an iteration swap roles, because the
/// recording refers to objects by how they looked, not by their old group ids.
#[test]
fn rule_733_repeat_follows_objects_that_swap_roles() {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-key",
        CardFace {
            name: "Test Key".into(),
            card_types: vec![CardType::Artifact],
            abilities: vec![Ability::Activated {
                costs: vec![Cost::Tap],
                effects: vec![Effect::Untap {
                    target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                        Filter::Tapped,
                    ))),
                }],
                is_mana_ability: false,
                restrictions: vec![],
            }],
            ..Default::default()
        },
    ));
    let mut game = new_game(cat, 7);
    let a = put_on_battlefield(&mut game, "test-key", 0);
    let b = game.gen_group_id();
    let mut tapped = ObjectState::new_card("test-key", PlayerId(0));
    tapped.tapped = true;
    game.battlefield.insert(tapped, Qty::ONE, false, b);
    let _ = game.advance();

    game.submit(Decision::StartRecording).unwrap();
    game.submit(Decision::ActivateAbility {
        group_id: a,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .unwrap();
    game.submit(Decision::ChooseTargets {
        targets: vec![TargetChoice::Object(b)],
    })
    .unwrap();
    pass_until_stack_empty(&mut game);
    game.submit(Decision::StopRecording).unwrap();
    // The key that was tapped is untapped now, and the other way round.
    game.submit(Decision::RepeatRecorded {
        times: Qty::from(5),
    })
    .expect("the shortcut follows the keys");
    game.submit(Decision::AcceptShortcut).expect("accepted");
}

fn ward_game() -> (Game, GroupId, GroupId) {
    let mut cat = bear_catalog();
    cat.add(CardDef::from_face(
        "test-warded",
        CardFace {
            name: "Test Warded".into(),
            card_types: vec![CardType::Creature],
            power: Some(1),
            toughness: Some(1),
            abilities: vec![Ability::Ward(vec![Cost::Mana(ManaCost {
                generic: 1,
                ..ManaCost::default()
            })])],
            ..Default::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-tapper",
        CardFace {
            name: "Test Tapper".into(),
            card_types: vec![CardType::Instant],
            mana_cost: Some(ManaCost::default()),
            abilities: vec![Ability::Spell(vec![Effect::Tap {
                target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                    Filter::HasType(CardType::Creature),
                ))),
            }])],
            ..Default::default()
        },
    ));
    let mut game = new_game(cat, 7);
    let warded = put_on_battlefield(&mut game, "test-warded", 1);
    let tapper = put_in_hand(&mut game, "test-tapper", 0);
    (game, warded, tapper)
}

fn cast_tapper_at(game: &mut Game, tapper: GroupId, warded: GroupId) {
    game.players[0]
        .mana_pool
        .add(mtg_ir::mana::ManaColor::Green, &Qty::ONE);
    game.submit_priority_cast(tapper);
    // The warded creature is the only creature, so it is the only legal target.
    if matches!(
        game.pending_request,
        Some(DecisionRequest::ChooseTargets { .. })
    ) {
        game.submit(Decision::ChooseTargets {
            targets: vec![TargetChoice::Object(warded)],
        })
        .expect("target");
    }
    let _ = game.advance();
}

/// 702.21a: ward counters the spell unless its controller pays the cost.
#[test]
fn rule_702_21a_ward_counters_the_spell_when_not_paid() {
    let (mut game, warded, tapper) = ward_game();
    cast_tapper_at(&mut game, tapper, warded);
    assert_eq!(
        game.stack.runs.len(),
        2,
        "the ward trigger is above the spell"
    );
    pass_until_ward_question(&mut game);
    game.submit(Decision::PayWard { pay: false })
        .expect("decline");
    pass_until_stack_empty(&mut game);
    assert!(!game.battlefield.find(warded).unwrap().state.tapped);
    assert_eq!(game.players[0].graveyard.total_count(), Qty::ONE);
}

#[test]
fn rule_702_21a_ward_lets_the_spell_resolve_when_paid() {
    let (mut game, warded, tapper) = ward_game();
    cast_tapper_at(&mut game, tapper, warded);
    pass_until_ward_question(&mut game);
    game.submit(Decision::PayWard { pay: true }).expect("pay");
    pass_until_stack_empty(&mut game);
    assert!(game.battlefield.find(warded).unwrap().state.tapped);
}

fn pass_until_ward_question(game: &mut Game) {
    for _ in 0..10 {
        match game.advance() {
            DecisionRequest::Priority { .. } => {
                game.submit(Decision::PassPriority).expect("pass");
            }
            DecisionRequest::PayWard { .. } => return,
            other => panic!("unexpected {other:?}"),
        }
    }
    panic!("no ward question");
}

fn mdfc_catalog() -> SimpleCatalog {
    let mut cat = SimpleCatalog::new();
    let spell_face = CardFace {
        name: "Test MDFC Spell Face".to_string(),
        mana_cost: Some(ManaCost {
            green: 1,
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
            amount: Value::Fixed(Qty::from(3)),
            player: PlayerRef::You,
        }])],
        ability_texts: Vec::new(),
        rooms: Vec::new(),
    };
    let land_face = CardFace {
        name: "Test MDFC Land Face".to_string(),
        mana_cost: None,
        additional_costs: Vec::new(),
        alternative_costs: Vec::new(),
        card_types: vec![CardType::Land],
        supertypes: Vec::new(),
        subtypes: Vec::new(),
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        enchant_filter: None,
        keywords: Vec::new(),
        abilities: Vec::new(),
        ability_texts: Vec::new(),
        rooms: Vec::new(),
    };
    cat.add(CardDef::with_faces(
        "test-mdfc-card",
        CardLayout::ModalDfc,
        vec![spell_face, land_face],
    ));
    cat
}

/// 712.12, 305.1, 601.2: Modal double-faced cards offer both faces when both are legal,
/// and only the legal face otherwise.
#[test]
fn rule_712_12_mdfc_offers_both_faces_when_both_legal_and_only_legal_otherwise() {
    // 1. Both faces legal: player has mana and land play available.
    {
        let mut game = new_game(mdfc_catalog(), 7);
        game.players[0].mana_pool.add(ManaColor::Green, &Qty::ONE);
        let card = put_in_hand(&mut game, "test-mdfc-card", 0);

        let actions = game.legal_priority_actions(0);
        assert!(actions.contains(&mtg_core::decision::PriorityAction::PlayLand { group_id: card }));
        assert!(
            actions.contains(&mtg_core::decision::PriorityAction::CastSpell { group_id: card })
        );

        game.advance();
        game.submit(Decision::CastSpell { group_id: card })
            .expect("cast mdfc");

        let req = game.advance();
        match req {
            DecisionRequest::ChooseFace { options, .. } => {
                assert_eq!(options.len(), 2);
                assert_eq!(options[0].name, "Test MDFC Spell Face");
                assert!(!options[0].is_land);
                assert_eq!(options[1].name, "Test MDFC Land Face");
                assert!(options[1].is_land);

                // Choosing the land face puts the land onto the battlefield
                game.submit(Decision::ChooseFace { choice_index: 1 })
                    .expect("choose land face");
            }
            other => panic!("expected ChooseFace request, got {other:?}"),
        }

        assert_eq!(game.lands_played_this_turn, 1);
        assert_eq!(game.battlefield.groups.len(), 1);
        assert_eq!(game.battlefield.groups[0].state.current_face, 1);
        assert_eq!(game.players[0].mana_pool.green, Qty::ONE);
    }

    // 2. Only spell face legal: player has mana, but already played a land this turn.
    {
        let mut game = new_game(mdfc_catalog(), 7);
        game.lands_played_this_turn = 1;
        game.players[0].mana_pool.add(ManaColor::Green, &Qty::ONE);
        let card = put_in_hand(&mut game, "test-mdfc-card", 0);

        let actions = game.legal_priority_actions(0);
        assert!(
            !actions.contains(&mtg_core::decision::PriorityAction::PlayLand { group_id: card })
        );
        assert!(
            actions.contains(&mtg_core::decision::PriorityAction::CastSpell { group_id: card })
        );

        game.advance();
        game.submit(Decision::CastSpell { group_id: card })
            .expect("cast mdfc");

        // Goes straight to casting the spell face without ChooseFace dialog
        assert_eq!(game.stack.runs.len(), 1);
        assert_eq!(game.stack.runs[0].state.current_face, 0);
        assert_eq!(game.players[0].mana_pool.green, Qty::ZERO);
    }

    // 3. Only land face legal: player has 0 mana, but land play available.
    {
        let mut game = new_game(mdfc_catalog(), 7);
        let card = put_in_hand(&mut game, "test-mdfc-card", 0);

        let actions = game.legal_priority_actions(0);
        assert!(actions.contains(&mtg_core::decision::PriorityAction::PlayLand { group_id: card }));
        assert!(
            !actions.contains(&mtg_core::decision::PriorityAction::CastSpell { group_id: card })
        );

        // Playing land directly puts the land onto the battlefield
        game.advance();
        game.submit(Decision::PlayLand { group_id: card })
            .expect("play land");

        assert_eq!(game.lands_played_this_turn, 1);
        assert_eq!(game.battlefield.groups.len(), 1);
        assert_eq!(game.battlefield.groups[0].state.current_face, 1);
    }

    // 4. Neither face legal: player has 0 mana and already played a land.
    {
        let mut game = new_game(mdfc_catalog(), 7);
        game.lands_played_this_turn = 1;
        let card = put_in_hand(&mut game, "test-mdfc-card", 0);

        let actions = game.legal_priority_actions(0);
        assert!(
            !actions.contains(&mtg_core::decision::PriorityAction::PlayLand { group_id: card })
        );
        assert!(
            !actions.contains(&mtg_core::decision::PriorityAction::CastSpell { group_id: card })
        );

        assert!(game.submit(Decision::PlayLand { group_id: card }).is_err());
        assert!(game.submit(Decision::CastSpell { group_id: card }).is_err());
    }
}

fn timing_catalog() -> SimpleCatalog {
    let mut cat = SimpleCatalog::new();
    let sorcery = CardFace {
        name: "Test Sorcery".to_string(),
        mana_cost: Some(ManaCost {
            green: 1,
            ..Default::default()
        }),
        additional_costs: Vec::new(),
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
        abilities: vec![Ability::Spell(vec![Effect::GainLife {
            amount: Value::Fixed(Qty::from(3)),
            player: PlayerRef::You,
        }])],
        ability_texts: Vec::new(),
        rooms: Vec::new(),
    };
    let land = CardFace {
        name: "Test Land".to_string(),
        mana_cost: None,
        card_types: vec![CardType::Land],
        abilities: Vec::new(),
        ..sorcery.clone()
    };
    cat.add(CardDef::from_face("test-sorcery", sorcery));
    cat.add(CardDef::from_face("test-land", land));
    cat
}

/// 601.2, 305.1: A card in the hand that cannot be played or cast comes with the reason.
#[test]
fn a_card_that_cannot_be_cast_or_played_says_why() {
    use mtg_core::decision::{BlockedCard, CastBlock};
    let blocked = |game: &Game| game.blocked_cards(0, &game.legal_priority_actions(0));

    // No mana for the sorcery.
    let mut game = new_game(timing_catalog(), 7);
    let sorcery = put_in_hand(&mut game, "test-sorcery", 0);
    assert_eq!(
        blocked(&game),
        vec![BlockedCard {
            group_id: sorcery,
            reason: CastBlock::NotEnoughMana
        }]
    );

    // With mana it can be cast, so nothing is blocked.
    game.players[0].mana_pool.add(ManaColor::Green, &Qty::ONE);
    assert!(blocked(&game).is_empty());

    // Outside the main phase a sorcery waits for its timing.
    game.step = Step::Upkeep;
    game.phase = Phase::Beginning;
    assert_eq!(
        blocked(&game),
        vec![BlockedCard {
            group_id: sorcery,
            reason: CastBlock::WrongTiming
        }]
    );

    // With the stack not empty or on another turn it is the same.
    game.step = Step::PreCombatMain;
    game.phase = Phase::PreCombatMain;
    game.active_player = 1;
    assert_eq!(blocked(&game)[0].reason, CastBlock::WrongTiming);
    game.active_player = 0;

    // A land: the land drop, then the timing.
    let land = put_in_hand(&mut game, "test-land", 0);
    assert!(blocked(&game).is_empty());
    game.lands_played_this_turn = 1;
    assert_eq!(
        blocked(&game),
        vec![BlockedCard {
            group_id: land,
            reason: CastBlock::LandAlreadyPlayed
        }]
    );
    game.step = Step::Upkeep;
    game.phase = Phase::Beginning;
    assert!(
        blocked(&game)
            .iter()
            .any(|b| b.group_id == land && b.reason == CastBlock::WrongTiming)
    );

    // The priority request carries the same list.
    game.step = Step::PreCombatMain;
    game.phase = Phase::PreCombatMain;
    match game.advance() {
        DecisionRequest::Priority { blocked, .. } => {
            assert_eq!(blocked.len(), 1);
            assert_eq!(blocked[0].group_id, land);
            assert_eq!(blocked[0].reason, CastBlock::LandAlreadyPlayed);
        }
        other => panic!("expected a priority request, got {other:?}"),
    }
}

/// 702.34a, 601.2a: A card with flashback in the graveyard is a card the seat has a way to cast.
/// The view lists it, and while it cannot be cast it comes with the reason, like a hand card.
#[test]
fn a_flashback_card_in_the_graveyard_is_listed_with_the_reason_it_cannot_be_cast() {
    use mtg_core::CardCatalog;
    use mtg_core::decision::{BlockedCard, CastBlock, PriorityAction};
    let mut cat = timing_catalog();
    let base = cat.get("test-sorcery").expect("sorcery").face;
    cat.add(CardDef::from_face(
        "test-flashback",
        CardFace {
            name: "Test Flashback".to_string(),
            alternative_costs: vec![Cost::Flashback(ManaCost {
                green: 2,
                ..Default::default()
            })],
            ..base
        },
    ));
    let mut game = new_game(cat, 7);
    let id = game.gen_group_id();
    game.players[0].graveyard.push_top(Group::new(
        id,
        Qty::ONE,
        ObjectState::new_card("test-flashback", PlayerId(0)),
    ));
    let other = game.gen_group_id();
    game.players[0].graveyard.push_top(Group::new(
        other,
        Qty::ONE,
        ObjectState::new_card("test-sorcery", PlayerId(0)),
    ));

    assert_eq!(game.seat_view(0).players[0].castable_outside_hand, vec![id]);
    assert_eq!(game.full_view().players[0].castable_outside_hand, vec![id]);
    assert!(
        game.seat_view(0).players[1]
            .castable_outside_hand
            .is_empty()
    );

    // One green is not the flashback cost.
    game.players[0].mana_pool.add(ManaColor::Green, &Qty::ONE);
    let actions = game.legal_priority_actions(0);
    assert!(!actions.contains(&PriorityAction::CastSpell { group_id: id }));
    assert_eq!(
        game.blocked_cards(0, &actions),
        vec![BlockedCard {
            group_id: id,
            reason: CastBlock::NotEnoughMana
        }]
    );

    // With the flashback cost it can be cast from the graveyard.
    game.players[0].mana_pool.add(ManaColor::Green, &Qty::ONE);
    let actions = game.legal_priority_actions(0);
    assert!(actions.contains(&PriorityAction::CastSpell { group_id: id }));
    assert!(game.blocked_cards(0, &actions).is_empty());
}

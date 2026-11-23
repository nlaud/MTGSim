//! Regression tests for the parts of the rules the text parser can say but the engine used to
//! ignore. Every card here is invented.

use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, GameStage, GroupId,
    ObjectState, Phase, PlayerId, Qty, SimpleCatalog, Step, TargetChoice,
};
use mtg_ir::card_face::CardFace;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::{Cmp, CounterKind, ObjRef, PlayerRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::Condition;
use mtg_ir::{Ability, StaticAbility};
use std::sync::Arc;

fn new_game(catalog: SimpleCatalog) -> Game {
    let config = FormatConfig {
        player_count: 2,
        starting_life: Qty::from(20),
        starting_hand_size: 0,
        max_hand_size: 7,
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

fn creature(id: &str, subtype: &str, power: i32, abilities: Vec<Ability>) -> CardDef {
    CardDef::from_face(
        id,
        CardFace {
            name: id.to_string(),
            card_types: vec![CardType::Creature],
            subtypes: vec![subtype.to_string()],
            power: Some(power),
            toughness: Some(power),
            abilities,
            ..CardFace::default()
        },
    )
}

fn power_of(game: &Game, id: GroupId) -> i32 {
    let group = game.battlefield.find(id).expect("on the battlefield");
    game.compute_characteristics(group).power.expect("power")
}

fn self_static(modifications: Vec<ContinuousModification>, cond: Option<Condition>) -> Ability {
    Ability::Static(StaticAbility {
        filter: Filter::SelfRef,
        modifications,
        condition: cond,
        replacement: None,
    })
}

/// A condition on the controller's life total switches a static ability on and off.
#[test]
fn life_total_condition_switches_a_static_ability() {
    let low_life = Condition::LifeTotal {
        player: PlayerRef::You,
        cmp: Cmp::LessOrEqual,
        value: Value::Fixed(Qty::from(5)),
    };
    let mut cat = SimpleCatalog::new();
    cat.add(creature(
        "test-berserker",
        "Warrior",
        2,
        vec![self_static(
            vec![ContinuousModification::ModifyPt {
                power: 3,
                toughness: 0,
            }],
            Some(low_life.clone()),
        )],
    ));
    let mut game = new_game(cat);
    let id = put_on_battlefield(&mut game, "test-berserker", 0);
    assert_eq!(power_of(&game, id), 2);
    assert!(!game.eval_condition(&low_life, 0));
    game.players[0].life = Qty::from(4);
    assert_eq!(power_of(&game, id), 5, "low life turns it on");
    assert!(game.eval_condition(&low_life, 0));
    assert!(!game.eval_condition(&Condition::Not(Box::new(low_life)), 0));
    game.players[0].life = Qty::from(9);
    assert_eq!(power_of(&game, id), 2, "and back off");
}

/// "As long as it has a shield counter on it" looks at the source.
#[test]
fn has_counter_condition_looks_at_the_source() {
    let mut cat = SimpleCatalog::new();
    cat.add(creature(
        "test-warded-ox",
        "Ox",
        2,
        vec![self_static(
            vec![ContinuousModification::ModifyPt {
                power: 1,
                toughness: 1,
            }],
            Some(Condition::HasCounter {
                target: ObjRef::Source,
                counter: CounterKind::Shield,
            }),
        )],
    ));
    let mut game = new_game(cat);
    let ox = put_on_battlefield(&mut game, "test-warded-ox", 0);
    assert_eq!(power_of(&game, ox), 2);
    game.modify_battlefield_state(ox, &Qty::ONE, |s| {
        s.counters.insert(CounterKind::Shield, Qty::ONE);
    });
    assert_eq!(power_of(&game, ox), 3);
    let has = Condition::HasCounter {
        target: ObjRef::Source,
        counter: CounterKind::Shield,
    };
    let trigger_ctx = mtg_core::events::TriggerContext::default();
    assert!(game.evaluate_condition_from(&has, 0, Some(ox), &trigger_ctx));
    assert!(!game.evaluate_condition_from(&has, 0, None, &trigger_ctx));
}

/// "Gets +1/+1 for each Bear you control" is worked out as the layers apply.
#[test]
fn modify_pt_value_counts_matching_permanents() {
    let bears = Value::CountMatching(Filter::And(vec![
        Filter::HasSubtype("Bear".into()),
        Filter::Controller(TargetController::You),
    ]));
    let mut cat = SimpleCatalog::new();
    cat.add(creature(
        "test-den-mother",
        "Bear",
        1,
        vec![self_static(
            vec![ContinuousModification::ModifyPtValue {
                power: bears.clone(),
                toughness: bears,
            }],
            None,
        )],
    ));
    cat.add(creature("test-cub", "Bear", 1, vec![]));
    let mut game = new_game(cat);
    let mother = put_on_battlefield(&mut game, "test-den-mother", 0);
    // She is a Bear herself, so she counts once.
    assert_eq!(power_of(&game, mother), 2);
    put_on_battlefield(&mut game, "test-cub", 0);
    assert_eq!(power_of(&game, mother), 3);
    put_on_battlefield(&mut game, "test-cub", 1);
    assert_eq!(
        power_of(&game, mother),
        3,
        "an opponent's Bear does not count"
    );
}

fn colossus_catalog() -> SimpleCatalog {
    let mut cat = SimpleCatalog::new();
    cat.add(creature("test-hulk", "Giant", 7, vec![]));
    cat.add(CardDef::from_face(
        "test-colossus",
        CardFace {
            name: "Test Colossus".into(),
            card_types: vec![CardType::Creature],
            subtypes: vec!["Giant".into()],
            mana_cost: Some(ManaCost {
                generic: 8,
                green: 2,
                ..ManaCost::default()
            }),
            power: Some(12),
            toughness: Some(12),
            abilities: vec![self_static(
                vec![ContinuousModification::CostReductionGeneric(
                    Value::GreatestPower(Filter::And(vec![
                        Filter::HasType(CardType::Creature),
                        Filter::Controller(TargetController::You),
                    ])),
                )],
                None,
            )],
            ..CardFace::default()
        },
    ));
    cat
}

/// "This spell costs {X} less to cast, where X is the greatest power among creatures you control."
#[test]
fn cost_reduction_generic_uses_the_greatest_power() {
    let base = ManaCost {
        generic: 8,
        green: 2,
        ..ManaCost::default()
    };
    let mut game = new_game(colossus_catalog());
    let none = game.compute_spell_cost(0, &base, Some("test-colossus"), 0, None);
    assert_eq!(none.generic, 8);
    put_on_battlefield(&mut game, "test-hulk", 0);
    let cost = game.compute_spell_cost(0, &base, Some("test-colossus"), 0, None);
    assert_eq!(cost.generic, 1);
    assert_eq!(cost.green, 2, "colored mana is never reduced");
    // The opponent's creature does not count.
    let mut game = new_game(colossus_catalog());
    put_on_battlefield(&mut game, "test-hulk", 1);
    let cost = game.compute_spell_cost(0, &base, Some("test-colossus"), 0, None);
    assert_eq!(cost.generic, 8);
}

/// 509.1b: an attacker that can't be blocked by more than one creature takes one blocker.
#[test]
fn cant_be_blocked_by_more_than_one_limits_blockers() {
    let mut cat = SimpleCatalog::new();
    cat.add(creature(
        "test-lone-wolf",
        "Wolf",
        3,
        vec![self_static(
            vec![ContinuousModification::CantBeBlockedByMoreThanOne],
            None,
        )],
    ));
    cat.add(creature("test-guard-a", "Guard", 1, vec![]));
    cat.add(creature("test-guard-b", "Guard", 2, vec![]));
    let mut game = new_game(cat);
    let wolf = put_on_battlefield(&mut game, "test-lone-wolf", 0);
    let a = put_on_battlefield(&mut game, "test-guard-a", 1);
    let b = put_on_battlefield(&mut game, "test-guard-b", 1);
    for g in game.battlefield.groups.iter_mut() {
        g.state.summoning_sick = false;
    }
    let mut blocked = false;
    for _ in 0..60 {
        match game.advance() {
            DecisionRequest::Priority { .. } => {
                game.submit(Decision::PassPriority).unwrap();
            }
            DecisionRequest::DeclareAttackers {
                legal_attackers,
                defenders,
                ..
            } => {
                assert!(legal_attackers.contains(&wolf));
                game.submit(Decision::DeclareAttackers {
                    attacks: vec![(wolf, Qty::ONE, defenders[0])],
                })
                .unwrap();
            }
            DecisionRequest::DeclareBlockers { .. } => {
                let block = |blocker| mtg_core::decision::BlockAssignment {
                    blocker,
                    blockers: Qty::ONE,
                    attacker: wolf,
                    attackers: Qty::ONE,
                    with_block: None,
                };
                assert!(
                    game.submit(Decision::DeclareBlockers {
                        blocks: vec![block(a), block(b)],
                    })
                    .is_err(),
                    "two blockers on the wolf are refused"
                );
                game.submit(Decision::DeclareBlockers {
                    blocks: vec![block(a)],
                })
                .expect("one blocker is fine");
                blocked = true;
                break;
            }
            _ => break,
        }
    }
    assert!(blocked, "the blockers were asked for");
}

/// An effect can name its source or a chosen target as one object.
#[test]
fn affected_ref_names_the_source_and_a_target() {
    let mut cat = SimpleCatalog::new();
    cat.add(creature(
        "test-martyr",
        "Cleric",
        1,
        vec![Ability::Activated {
            costs: vec![],
            effects: vec![
                Effect::Destroy {
                    target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                        Filter::And(vec![
                            Filter::HasType(CardType::Creature),
                            Filter::Controller(TargetController::Opponent),
                        ]),
                    ))),
                },
                Effect::Sacrifice {
                    target: Affected::Ref(ObjRef::Source),
                },
            ],
            is_mana_ability: false,
            restrictions: vec![],
        }],
    ));
    cat.add(creature("test-victim", "Ox", 2, vec![]));
    let mut game = new_game(cat);
    let martyr = put_on_battlefield(&mut game, "test-martyr", 0);
    let victim = put_on_battlefield(&mut game, "test-victim", 1);
    let _ = game.advance();
    game.submit(Decision::ActivateAbility {
        group_id: martyr,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .expect("activate");
    if let Some(DecisionRequest::ChooseTargets { .. }) = game.pending_request {
        game.submit(Decision::ChooseTargets {
            targets: vec![TargetChoice::Object(victim)],
        })
        .expect("target");
    }
    for _ in 0..20 {
        match game.advance() {
            DecisionRequest::Priority { .. } if game.stack.runs.is_empty() => break,
            DecisionRequest::Priority { .. } => {
                game.submit(Decision::PassPriority).unwrap();
            }
            _ => break,
        }
    }
    assert!(
        game.battlefield.find(martyr).is_none(),
        "the source was sacrificed"
    );
    assert!(game.battlefield.find(victim).is_none(), "the target died");
}

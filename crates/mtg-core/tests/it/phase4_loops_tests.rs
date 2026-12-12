//! M12: recorded shortcuts, the fast path, and mandatory loops (rules 733, 104.4b).

use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, GameStage, Group, GroupId,
    ObjectKind, ObjectState, PlayerId, Qty, SimpleCatalog, TargetChoice,
};
use mtg_ir::ability::ActivationRestriction;
use mtg_ir::card_type::SuperType;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{EventPattern, PlayerFilter, Trigger, TriggeredAbility};
use mtg_ir::zone::ZoneKind;
use mtg_ir::{Ability, CardFace};
use std::sync::Arc;

const MAGE: &str = "test-mirror-mage";
const RESTORER: &str = "test-restorer";

fn mage_ability(restrictions: Vec<ActivationRestriction>) -> Ability {
    Ability::Activated {
        costs: vec![Cost::Tap],
        effects: vec![Effect::CreateTokenCopy {
            target: TargetSpec::new(
                TargetFilter::Permanent(Filter::And(vec![
                    Filter::Not(Box::new(Filter::SelfRef)),
                    Filter::HasType(CardType::Creature),
                    Filter::Not(Box::new(Filter::HasSupertype(SuperType::Legendary))),
                    Filter::Controller(TargetController::You),
                ])),
                1,
            ),
            count: Value::Fixed(Qty::ONE),
            exceptions: vec![ContinuousModification::AddKeyword(KeywordId::Haste)],
            player: PlayerRef::You,
        }],
        is_mana_ability: false,
        restrictions,
    }
}

fn restorer_ability() -> Ability {
    Ability::Triggered(TriggeredAbility {
        trigger: Trigger::Event {
            event: EventPattern::ZoneChange {
                filter: Filter::SelfRef,
                from: None,
                to: Some(ZoneKind::Battlefield),
            },
            one_or_more: false,
        },
        effects: vec![Effect::Untap {
            target: Affected::Target(TargetSpec::new(TargetFilter::Permanent(Filter::Tapped), 1)),
        }],
        optional: false,
        intervening_if: None,
        limit: None,
    })
}

fn creature(id: &str, abilities: Vec<Ability>) -> CardDef {
    CardDef::from_face(
        id,
        CardFace {
            name: id.to_string(),
            card_types: vec![CardType::Creature],
            power: Some(1),
            toughness: Some(1),
            abilities,
            ..CardFace::default()
        },
    )
}

fn new_game(cat: SimpleCatalog, life: i64) -> Game {
    let config = FormatConfig {
        player_count: 2,
        starting_life: Qty::from(life),
        starting_hand_size: 0,
        ..FormatConfig::default()
    };
    let mut game = Game::new(
        config,
        mtg_core::SeatDeck::from_mains(vec![vec![], vec![]]),
        3,
        Arc::new(cat),
    )
    .expect("game");
    game.stage = GameStage::Play;
    game.turn_number = 1;
    game.phase = mtg_core::Phase::PreCombatMain;
    game.step = mtg_core::Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);
    game
}

fn put(game: &mut Game, card: &str) -> GroupId {
    let id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card(card, PlayerId(0)),
        Qty::ONE,
        false,
        id,
    );
    id
}

fn pass_until_stack_empty(game: &mut Game) {
    for _ in 0..100 {
        match game.advance() {
            DecisionRequest::Priority { .. } => {
                if game.stack.runs.is_empty() && game.pending_triggers.is_empty() {
                    return;
                }
                game.submit(Decision::PassPriority).expect("pass");
            }
            DecisionRequest::OrderTriggers { groups, .. } => {
                let order = (0..groups.len()).collect();
                game.submit(Decision::OrderTriggers { order })
                    .expect("order");
            }
            DecisionRequest::GameOver(_) => return,
            other => panic!("unexpected request {other:?}"),
        }
    }
    panic!("stack never emptied");
}

/// The combo: the Mage copies the Restorer, and the Restorer token untaps the Mage.
/// Returns the game right after the first recorded iteration.
fn combo() -> Game {
    let mut cat = SimpleCatalog::new();
    cat.add(creature(MAGE, vec![mage_ability(vec![])]));
    cat.add(creature(RESTORER, vec![restorer_ability()]));
    let mut game = new_game(cat, 20);
    let mage = put(&mut game, MAGE);
    let restorer = put(&mut game, RESTORER);
    game.advance();

    game.submit(Decision::StartRecording).expect("start");
    game.submit(Decision::ActivateAbility {
        group_id: mage,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .expect("activate");
    game.submit(Decision::ChooseTargets {
        targets: vec![TargetChoice::Object(restorer)],
    })
    .expect("targets");
    pass_until_stack_empty(&mut game);
    game.submit(Decision::StopRecording).expect("stop");
    game
}

/// The game without group ids, so a fast run and a slow run compare equal.
fn fingerprint(game: &Game) -> String {
    let zone = |groups: &[Group]| {
        let mut v: Vec<String> = groups
            .iter()
            .map(|g| format!("{:?} x{}", g.state, g.qty))
            .collect();
        v.sort();
        v.join(";")
    };
    let mut out = String::new();
    for (seat, p) in game.players.iter().enumerate() {
        out += &format!(
            "seat{seat} life={} mana={:?} lost={} hand=[{}] gy=[{}] lib=[{}]\n",
            p.life,
            p.mana_pool,
            p.lost,
            zone(&p.hand.groups),
            zone(&p.graveyard.runs),
            zone(&p.library.runs),
        );
    }
    out += &format!("bf=[{}]\n", zone(&game.battlefield.groups));
    out += &format!("stack=[{}]\n", zone(&game.stack.runs));
    out += &format!("{:?} {:?} {:?}\n", game.stage, game.phase, game.step);
    out
}

fn token_count(game: &Game) -> Qty {
    let mut total = Qty::ZERO;
    for g in &game.battlefield.groups {
        if matches!(g.state.kind, ObjectKind::Token(_)) {
            total += &g.qty;
        }
    }
    total
}

#[test]
fn fast_path_matches_a_slow_run_for_small_counts() {
    let base = combo();
    assert_eq!(token_count(&base), Qty::ONE, "one recorded iteration");
    for n in 1..=12 {
        let mut fast = base.clone();
        let mut slow = base.clone();
        fast.repeat_recorded_with(Qty::from(n), true)
            .expect("fast repeat");
        slow.repeat_recorded_with(Qty::from(n), false)
            .expect("slow repeat");
        assert_eq!(
            fingerprint(&fast),
            fingerprint(&slow),
            "repeat {n} differs between the fast and the slow path"
        );
        assert_eq!(token_count(&fast), Qty::from(1 + n));
    }
}

#[test]
fn a_huge_count_is_one_step() {
    let mut game = combo();
    let times: Qty = "1000000000000000000000000000000".parse().unwrap();
    game.repeat_recorded_with(times.clone(), true)
        .expect("repeat");
    assert_eq!(token_count(&game), &times + &Qty::ONE);
    // The Mage is untapped and ready, as after every iteration.
    let mage = game
        .battlefield
        .groups
        .iter()
        .find(|g| matches!(&g.state.kind, ObjectKind::Card(id) if id == MAGE))
        .expect("mage");
    assert!(!mage.state.tapped);
    // The log keeps the shortcut itself, not a million decisions.
    assert!(game.decision_log.len() < 20);
    assert!(matches!(
        game.decision_log.last(),
        Some(Decision::RepeatRecorded { .. })
    ));
}

#[test]
fn the_shortcut_replays_from_the_decision_log() {
    let mut game = combo();
    game.submit(Decision::RepeatRecorded {
        times: Qty::from(5),
    })
    .expect("repeat");
    game.submit(Decision::AcceptShortcut).expect("accept");
    let expected = fingerprint(&game);
    // Replay: the same decisions on a fresh copy of the starting game.
    let mut cat = SimpleCatalog::new();
    cat.add(creature(MAGE, vec![mage_ability(vec![])]));
    cat.add(creature(RESTORER, vec![restorer_ability()]));
    let mut fresh = new_game(cat, 20);
    let mage = put(&mut fresh, MAGE);
    let restorer = put(&mut fresh, RESTORER);
    fresh.advance();
    assert_eq!(mage, GroupId(1));
    assert_eq!(restorer, GroupId(2));
    for d in game.decision_log.clone() {
        fresh.advance();
        fresh.submit(d).expect("replayed decision");
    }
    fresh.advance();
    assert_eq!(fingerprint(&fresh), expected);
}

#[test]
fn an_illegal_iteration_stops_with_a_clear_message() {
    let mut cat = SimpleCatalog::new();
    cat.add(creature(
        MAGE,
        vec![mage_ability(vec![ActivationRestriction::OncePerTurn])],
    ));
    cat.add(creature(RESTORER, vec![restorer_ability()]));
    let mut game = new_game(cat, 20);
    let mage = put(&mut game, MAGE);
    let restorer = put(&mut game, RESTORER);
    game.advance();
    game.submit(Decision::StartRecording).unwrap();
    game.submit(Decision::ActivateAbility {
        group_id: mage,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .unwrap();
    game.submit(Decision::ChooseTargets {
        targets: vec![TargetChoice::Object(restorer)],
    })
    .unwrap();
    pass_until_stack_empty(&mut game);
    game.submit(Decision::StopRecording).unwrap();
    let before = fingerprint(&game);

    let err = game
        .submit(Decision::RepeatRecorded {
            times: Qty::from(3),
        })
        .expect_err("the Mage may only activate once each turn");
    assert!(
        err.to_string().contains("Iteration 1 became illegal"),
        "unclear message: {err}"
    );
    assert_eq!(
        fingerprint(&game),
        before,
        "a refused shortcut changes nothing"
    );
}

#[test]
fn recording_needs_a_start_and_a_stop() {
    let mut game = combo();
    assert!(game.submit(Decision::StopRecording).is_err());
    game.submit(Decision::StartRecording).unwrap();
    assert!(game.submit(Decision::StartRecording).is_err());
    assert!(
        game.submit(Decision::RepeatRecorded { times: Qty::ONE })
            .is_err()
    );
}

/// A loop that costs life ends the game at the right iteration instead of the fast path
/// pushing life below zero.
#[test]
fn a_loop_that_costs_life_ends_when_the_player_loses() {
    let mut cat = SimpleCatalog::new();
    cat.add(creature(
        "test-leech",
        vec![Ability::Activated {
            costs: vec![Cost::Tap],
            effects: vec![
                Effect::LoseLife {
                    amount: Value::Fixed(Qty::ONE),
                    player: PlayerRef::You,
                },
                Effect::Untap {
                    target: Affected::Filtered(Filter::SelfRef),
                },
            ],
            is_mana_ability: false,
            restrictions: vec![],
        }],
    ));
    let mut game = new_game(cat, 20);
    let leech = put(&mut game, "test-leech");
    game.advance();
    game.submit(Decision::StartRecording).unwrap();
    game.submit(Decision::ActivateAbility {
        group_id: leech,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .unwrap();
    pass_until_stack_empty(&mut game);
    game.submit(Decision::StopRecording).unwrap();
    assert_eq!(game.players[0].life, Qty::from(19));

    game.repeat_recorded_with(Qty::from(1000), true).unwrap();
    match &game.stage {
        GameStage::Over(go) => assert_eq!(go.winner, Some(1)),
        other => panic!("expected the game to end, got {other:?}"),
    }
    assert!(!game.players[0].life.is_positive());
}

/// Two watchers that undo each other make a mandatory loop, which is a draw.
#[test]
fn a_mandatory_loop_is_a_draw() {
    let gain_watcher = |event: EventPattern, effect: Effect| {
        Ability::Triggered(TriggeredAbility {
            trigger: Trigger::Event {
                event,
                one_or_more: false,
            },
            effects: vec![effect],
            optional: false,
            intervening_if: None,
            limit: None,
        })
    };
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-wane",
        CardFace {
            name: "Test Wane".to_string(),
            card_types: vec![CardType::Enchantment],
            abilities: vec![gain_watcher(
                EventPattern::LifeGained {
                    player: PlayerFilter::You,
                },
                Effect::LoseLife {
                    amount: Value::Fixed(Qty::ONE),
                    player: PlayerRef::You,
                },
            )],
            ..CardFace::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-wax",
        CardFace {
            name: "Test Wax".to_string(),
            card_types: vec![CardType::Enchantment],
            abilities: vec![gain_watcher(
                EventPattern::LifeLost {
                    player: PlayerFilter::You,
                },
                Effect::GainLife {
                    amount: Value::Fixed(Qty::ONE),
                    player: PlayerRef::You,
                },
            )],
            ..CardFace::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-sip",
        CardFace {
            name: "Test Sip".to_string(),
            card_types: vec![CardType::Instant],
            abilities: vec![Ability::Spell(vec![Effect::GainLife {
                amount: Value::Fixed(Qty::ONE),
                player: PlayerRef::You,
            }])],
            ..CardFace::default()
        },
    ));
    let mut game = new_game(cat, 20);
    put(&mut game, "test-wane");
    put(&mut game, "test-wax");
    let sip = game.gen_group_id();
    game.stack.runs.insert(
        0,
        Group::new(
            sip,
            Qty::ONE,
            ObjectState::new_card("test-sip", PlayerId(0)),
        ),
    );
    game.advance();
    for _ in 0..200 {
        match game.advance() {
            DecisionRequest::Priority { .. } => {
                game.submit(Decision::PassPriority).unwrap();
            }
            DecisionRequest::GameOver(go) => {
                assert_eq!(go.winner, None, "a mandatory loop is a draw");
                return;
            }
            DecisionRequest::OrderTriggers { groups, .. } => {
                let order = (0..groups.len()).collect();
                game.submit(Decision::OrderTriggers { order }).unwrap();
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    panic!("the loop never ended");
}

#[test]
fn an_old_replay_repeat_without_an_answer_is_accepted_when_it_plays() {
    let mut game = combo();
    game.submit(Decision::RepeatRecorded {
        times: Qty::from(5),
    })
    .expect("repeat");
    assert!(matches!(
        game.pending_request,
        Some(DecisionRequest::ShortcutProposal { seat: 1, .. })
    ));
    game.submit_replayed(Decision::PassPriority)
        .expect("the proposal is accepted and the pass is played");
    assert_eq!(token_count(&game), Qty::from(6));
}

#[test]
fn a_shortcut_cannot_be_answered_by_other_decisions() {
    let mut game = combo();
    game.submit(Decision::RepeatRecorded {
        times: Qty::from(5),
    })
    .expect("repeat");
    assert!(game.submit(Decision::PassPriority).is_err());
    assert!(
        game.submit(Decision::ShortenShortcut {
            times: Qty::from(5)
        })
        .is_err(),
        "a shortened shortcut must repeat fewer times"
    );
    assert!(matches!(
        game.pending_request,
        Some(DecisionRequest::ShortcutProposal { .. })
    ));
}

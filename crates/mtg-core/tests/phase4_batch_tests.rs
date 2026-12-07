//! M11: resolving K identical stack objects in one step equals K single steps.

use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, Group, ObjectState, PlayerId,
    Qty, Rng, SimpleCatalog, TargetChoice,
};
use mtg_ir::effect::Effect;
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::{CounterKind, PlayerRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{EventPattern, PlayerFilter, Trigger, TriggerLimit, TriggeredAbility};
use mtg_ir::{Ability, CardFace};
use std::sync::Arc;

fn fixed(n: i64) -> Value {
    Value::Fixed(Qty::from(n))
}

fn spell(id: &str, effects: Vec<Effect>) -> CardDef {
    CardDef::from_face(
        id,
        CardFace {
            name: id.to_string(),
            card_types: vec![CardType::Instant],
            abilities: vec![Ability::Spell(effects)],
            ..CardFace::default()
        },
    )
}

fn watcher(id: &str, event: EventPattern, limit: Option<TriggerLimit>) -> CardDef {
    CardDef::from_face(
        id,
        CardFace {
            name: id.to_string(),
            card_types: vec![CardType::Enchantment],
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Event {
                    event,
                    one_or_more: false,
                },
                effects: vec![Effect::LoseLife {
                    amount: fixed(1),
                    player: PlayerRef::Each(Filter::Controller(TargetController::Opponent)),
                }],
                optional: false,
                intervening_if: None,
                limit,
            })],
            ..CardFace::default()
        },
    )
}

fn token_effect() -> Effect {
    Effect::CreateToken {
        count: fixed(2),
        power: 1,
        toughness: 1,
        colors: vec![],
        subtypes: vec!["Spirit".to_string()],
        card_types: vec![],
        keywords: vec![],
        abilities: vec![],
        player: PlayerRef::You,
        name: None,
        supertypes: Vec::new(),
    }
}

fn catalog() -> Arc<SimpleCatalog> {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-card",
        CardFace {
            name: "Test Card".to_string(),
            card_types: vec![CardType::Artifact],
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
    cat.add(spell(
        "test-gain",
        vec![Effect::GainLife {
            amount: fixed(2),
            player: PlayerRef::You,
        }],
    ));
    cat.add(spell(
        "test-drain",
        vec![
            Effect::LoseLife {
                amount: fixed(1),
                player: PlayerRef::Each(Filter::Controller(TargetController::Opponent)),
            },
            Effect::Draw {
                count: fixed(1),
                player: PlayerRef::You,
            },
        ],
    ));
    cat.add(spell(
        "test-swarm",
        vec![
            token_effect(),
            Effect::AddMana {
                player: PlayerRef::You,
                mana: ManaProduction::Fixed(ManaCost {
                    red: 1,
                    ..ManaCost::default()
                }),
            },
        ],
    ));
    cat.add(spell(
        "test-bolt",
        vec![Effect::DealDamage {
            target: mtg_ir::effect::Affected::Target(TargetSpec::new(TargetFilter::Player, 1)),
            amount: fixed(1),
        }],
    ));
    cat.add(spell(
        "test-grow",
        vec![Effect::PutCounters {
            target: mtg_ir::effect::Affected::Target(TargetSpec::new(
                TargetFilter::Permanent(Filter::HasType(CardType::Creature)),
                1,
            )),
            counter: CounterKind::P1P1,
            count: fixed(1),
        }],
    ));
    // Not in a batch class, so a run of it resolves one object at a time.
    cat.add(spell(
        "test-drain-count",
        vec![
            token_effect(),
            Effect::GainLife {
                amount: Value::CountMatching(Filter::HasType(CardType::Creature)),
                player: PlayerRef::You,
            },
        ],
    ));
    cat.add(watcher(
        "test-life-watcher",
        EventPattern::LifeGained {
            player: PlayerFilter::You,
        },
        None,
    ));
    cat.add(watcher(
        "test-limited-watcher",
        EventPattern::DrawCard {
            player: PlayerFilter::You,
            order: None,
        },
        Some(TriggerLimit::OnceEachTurn),
    ));
    cat.add(watcher(
        "test-token-watcher",
        EventPattern::TokenCreated {
            filter: Filter::HasType(CardType::Creature),
            player: PlayerFilter::You,
        },
        None,
    ));
    Arc::new(cat)
}

fn new_game(cat: Arc<SimpleCatalog>) -> Game {
    let config = FormatConfig {
        player_count: 2,
        starting_life: Qty::from(1000),
        starting_hand_size: 0,
        ..FormatConfig::default()
    };
    let mut game = Game::new(
        config,
        mtg_core::SeatDeck::from_mains(vec![vec![], vec![]]),
        7,
        cat,
    )
    .expect("game new");
    game.stage = mtg_core::GameStage::Play;
    game.turn_number = 1;
    game.phase = mtg_core::Phase::PreCombatMain;
    game.step = mtg_core::Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);
    for seat in 0..2 {
        let id = game.gen_group_id();
        game.players[seat].library.push_bottom(Group::new(
            id,
            Qty::from(80),
            ObjectState::new_card("test-card", PlayerId(seat)),
        ));
    }
    game
}

/// The state of a game without group ids, so two games compare equal when their objects do.
fn fingerprint(game: &Game) -> String {
    let zone = |groups: &[Group]| {
        let mut v: Vec<String> = groups
            .iter()
            .map(|g| {
                // Group ids differ between the two builds, so only the fact of a link counts.
                let mut state = g.state.clone();
                state.put_with = state.put_with.map(|_| mtg_core::object::GroupId(0));
                format!("{:?} x{}", state, g.qty)
            })
            .collect();
        v.sort();
        v.join(";")
    };
    let mut out = String::new();
    for (seat, p) in game.players.iter().enumerate() {
        out += &format!(
            "seat{seat} life={} mana={:?} lost={} hand=[{}] gy=[{}] lib=[{}] drawn={}\n",
            p.life,
            p.mana_pool,
            p.lost,
            zone(&p.hand.groups),
            zone(&p.graveyard.runs),
            zone(&p.library.runs),
            p.cards_drawn_this_turn,
        );
    }
    out += &format!("bf=[{}]\n", zone(&game.battlefield.groups));
    out += &format!("stack=[{}]\n", zone(&game.stack.runs));
    out += &format!("exile=[{}]\n", zone(&game.exile.groups));
    out
}

/// Passes priority until the stack and the triggers are done.
fn drain(game: &mut Game) {
    for _ in 0..10_000 {
        let req = game.advance();
        match req {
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
            other => panic!("unexpected request {other:?}"),
        }
    }
    panic!(
        "stack never emptied: stack={:?} pending={} req={:?}",
        game.stack
            .runs
            .iter()
            .map(|g| (format!("{:?}", g.state.kind), g.qty.clone()))
            .collect::<Vec<_>>(),
        game.pending_triggers.len(),
        game.pending_request
    );
}

const SPELLS: [&str; 6] = [
    "test-gain",
    "test-drain",
    "test-swarm",
    "test-bolt",
    "test-grow",
    "test-drain-count",
];
const WATCHERS: [&str; 3] = [
    "test-life-watcher",
    "test-limited-watcher",
    "test-token-watcher",
];

/// Builds a random stack of runs of identical objects, with or without a watcher.
/// With `split`, every run is written out as single objects instead.
fn random_game(cat: &Arc<SimpleCatalog>, rng: &mut Rng, split: bool) -> Game {
    let mut game = new_game(cat.clone());
    let bear = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-bear", PlayerId(0)),
        Qty::ONE,
        false,
        bear,
    );
    if rng.next_bounded(2) == 1 {
        let w = WATCHERS[rng.next_bounded(WATCHERS.len() as u64) as usize];
        let id = game.gen_group_id();
        game.battlefield
            .insert(ObjectState::new_card(w, PlayerId(0)), Qty::ONE, false, id);
    }
    let runs = 1 + rng.next_bounded(3);
    for _ in 0..runs {
        let name = SPELLS[rng.next_bounded(SPELLS.len() as u64) as usize];
        let qty = 1 + rng.next_bounded(6);
        let mut state = ObjectState::new_card(name, PlayerId(0));
        state.targets = match name {
            "test-bolt" => vec![TargetChoice::Player(PlayerId(1))],
            "test-grow" => vec![TargetChoice::Object(bear)],
            _ => vec![],
        };
        if split {
            for _ in 0..qty {
                let id = game.gen_group_id();
                game.stack
                    .runs
                    .insert(0, Group::new(id, Qty::ONE, state.clone()));
            }
        } else {
            let id = game.gen_group_id();
            game.stack
                .runs
                .insert(0, Group::new(id, Qty::from(qty), state));
        }
    }
    game
}

#[test]
fn batched_runs_match_single_steps() {
    let cat = catalog();
    for seed in 0..300u64 {
        let mut rng_a = Rng::seed_from_u64(seed);
        let mut rng_b = Rng::seed_from_u64(seed);
        let mut batched = random_game(&cat, &mut rng_a, false);
        let mut single = random_game(&cat, &mut rng_b, true);
        drain(&mut batched);
        drain(&mut single);
        assert_eq!(
            fingerprint(&batched),
            fingerprint(&single),
            "seed {seed} differs"
        );
    }
}

/// A run with no watcher and only order-independent effects is one step.
#[test]
fn plain_run_resolves_in_one_step() {
    let cat = catalog();
    let mut game = new_game(cat);
    let id = game.gen_group_id();
    game.stack.runs.insert(
        0,
        Group::new(
            id,
            Qty::from(1_000_000i64),
            ObjectState::new_card("test-gain", PlayerId(0)),
        ),
    );
    game.resolve_top_of_stack();
    assert!(game.stack.runs.is_empty());
    assert_eq!(game.players[0].life, Qty::from(1000 + 2_000_000i64));
}

/// A watcher of the events the run makes forces one object at a time.
#[test]
fn watched_run_resolves_one_object_at_a_time() {
    let cat = catalog();
    let mut game = new_game(cat);
    let w = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-life-watcher", PlayerId(0)),
        Qty::ONE,
        false,
        w,
    );
    let id = game.gen_group_id();
    game.stack.runs.insert(
        0,
        Group::new(
            id,
            Qty::from(3),
            ObjectState::new_card("test-gain", PlayerId(0)),
        ),
    );
    game.resolve_top_of_stack();
    assert_eq!(game.stack.total_count(), Qty::from(2));
    assert_eq!(game.players[0].life, Qty::from(1002));
}

/// An effect outside the order-independent classes forces one object at a time.
#[test]
fn order_dependent_run_resolves_one_object_at_a_time() {
    let cat = catalog();
    let mut game = new_game(cat);
    let id = game.gen_group_id();
    game.stack.runs.insert(
        0,
        Group::new(
            id,
            Qty::from(3),
            ObjectState::new_card("test-drain-count", PlayerId(0)),
        ),
    );
    game.resolve_top_of_stack();
    assert_eq!(game.stack.total_count(), Qty::from(2));
}

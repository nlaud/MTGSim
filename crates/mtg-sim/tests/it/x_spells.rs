//! Bots and spells with X in the cost: a bot must announce an X it can pay and never loop.

use mtg_core::decision::Decision;
use mtg_core::{CardDef, CardType, FormatConfig, SimpleCatalog};
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::{Ability, CardFace};
use mtg_sim::bot::{Bot, HeuristicBot, RandomBot};
use mtg_sim::runner::{GameCaps, GameRecord, play_game};
use std::sync::Arc;

fn catalog() -> Arc<SimpleCatalog> {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face(
        "test-mountain",
        CardFace {
            name: "Test Mountain".to_string(),
            card_types: vec![CardType::Land],
            subtypes: vec!["Mountain".to_string()],
            abilities: vec![Ability::Activated {
                costs: vec![Cost::Tap],
                effects: vec![Effect::AddMana {
                    player: PlayerRef::You,
                    mana: ManaProduction::Fixed(ManaCost {
                        red: 1,
                        ..Default::default()
                    }),
                }],
                is_mana_ability: true,
                restrictions: vec![],
            }],
            ..Default::default()
        },
    ));
    // {X}{R} instant: deals X damage to target player.
    cat.add(CardDef::from_face(
        "test-blaze",
        CardFace {
            name: "Test Blaze".to_string(),
            card_types: vec![CardType::Instant],
            mana_cost: Some(ManaCost {
                red: 1,
                x: 1,
                ..Default::default()
            }),
            abilities: vec![Ability::Spell(vec![Effect::DealDamage {
                target: Affected::Target(TargetSpec::single(TargetFilter::Player)),
                amount: Value::X,
            }])],
            ..Default::default()
        },
    ));
    Arc::new(cat)
}

fn deck() -> Vec<String> {
    let mut cards = vec!["test-mountain".to_string(); 22];
    cards.extend(vec!["test-blaze".to_string(); 18]);
    cards
}

fn play(bots: Vec<Box<dyn Bot>>, seed: u64) -> GameRecord {
    play_game(
        FormatConfig::default(),
        vec![deck(), deck()],
        seed,
        bots,
        GameCaps {
            max_turns: 40,
            max_decisions: 4000,
            ..GameCaps::default()
        },
        catalog(),
    )
}

#[test]
fn a_heuristic_bot_announces_x_and_does_not_cancel_casts() {
    for seed in 1..=6 {
        let bots: Vec<Box<dyn Bot>> =
            vec![Box::new(HeuristicBot::new()), Box::new(HeuristicBot::new())];
        let record = play(bots, seed);
        assert_eq!(record.engine_error, None, "seed {seed}");
        assert!(!record.capped, "seed {seed} hit the cap");
        assert_eq!(record.bot_loops, 0, "seed {seed} looped");
        assert!(
            !record.decision_list.contains(&Decision::CancelCast),
            "seed {seed} cancelled a cast"
        );
        // A turn is a few dozen decisions at most: pass priority, a land, a cast and its payment.
        assert!(
            record.decisions <= record.turns.max(1) * 30,
            "seed {seed}: {} decisions in {} turns",
            record.decisions,
            record.turns
        );
        let announced: Vec<i64> = record
            .decision_list
            .iter()
            .filter_map(|d| match d {
                Decision::ChooseX { x_value } => x_value.to_i64(),
                _ => None,
            })
            .collect();
        assert!(!announced.is_empty(), "seed {seed} never cast the X spell");
        assert!(
            announced.iter().any(|x| *x >= 2),
            "seed {seed}: X was never larger than 1: {announced:?}"
        );
    }
}

#[test]
fn the_runner_never_lets_a_bot_recast_a_cancelled_spell_forever() {
    // The random bot cancels casts at random, so only the runner stops a cast and cancel loop.
    for seed in 1..=6 {
        let bots: Vec<Box<dyn Bot>> = vec![Box::new(RandomBot::new()), Box::new(RandomBot::new())];
        let record = play(bots, seed);
        assert_eq!(record.engine_error, None, "seed {seed}");
        assert!(
            record.decisions < 4000 && record.bot_loops == 0,
            "seed {seed}: {} decisions, {} loops",
            record.decisions,
            record.bot_loops
        );
    }
}

#[test]
fn a_cancelled_cast_is_not_offered_again_in_the_same_step() {
    use mtg_core::game::Game;
    use mtg_core::rng::Rng;
    use mtg_sim::bot::BotContext;

    let mut game = Game::new(
        FormatConfig::default(),
        mtg_core::SeatDeck::from_mains(vec![deck(), deck()]),
        3,
        catalog(),
    )
    .expect("game");
    // Play to the first priority with the blaze castable.
    let mut bots = [HeuristicBot::new(), HeuristicBot::new()];
    let mut rng = Rng::seed_from_u64(1);
    let mut group = None;
    for _ in 0..400 {
        let req = game.advance();
        let Some(seat) = req.seat() else { break };
        let mut ctx = BotContext::lazy(seat, &req, &mut rng, &game);
        let choice = bots[seat].decide(&mut ctx);
        if let Decision::CastSpell { group_id } = choice {
            group = Some((seat, group_id));
            break;
        }
        game.submit(choice).expect("submit");
    }
    let (seat, group_id) = group.expect("a bot casts the blaze");
    let req = game.advance();
    let ctx = BotContext::lazy(seat, &req, &mut rng, &game).with_excluded_casts(vec![group_id]);
    assert!(
        !ctx.candidate_decisions()
            .contains(&Decision::CastSpell { group_id }),
        "the excluded cast is still offered"
    );
    assert!(ctx.candidate_decisions().contains(&Decision::PassPriority));
}

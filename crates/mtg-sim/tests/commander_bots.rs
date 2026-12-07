//! The bots answer every request of a four seat Commander game with a legal decision, cast their
//! commanders from the command zone and take their companions (rules 903.8 and 116.2g).

use mtg_core::SeatDeck;
use mtg_core::decision::{Decision, DecisionRequest};
use mtg_core::game::Game;
use mtg_core::replay::{CommanderRules, FormatConfig};
use mtg_core::rng::Rng;
use mtg_core::{Qty, check_game_invariants};
use mtg_sim::bot::{Bot, BotContext, HeuristicBot, RandomBot, candidate_decisions, is_legal};
use mtg_sim::workload::Workload;

/// The first id of the deck whose cards are not lands, taken out of the deck.
fn take_spell(deck: &mut Vec<String>, game_catalog: &Workload, skip: usize) -> String {
    let position = deck
        .iter()
        .enumerate()
        .filter(|(_, id)| {
            game_catalog
                .catalog
                .get(id)
                .is_some_and(|def| !def.is_land())
        })
        .map(|(i, _)| i)
        .nth(skip)
        .expect("a spell in the deck");
    deck.remove(position)
}

/// Removes and returns all copies of the `skip`-th non-land card from `deck` so it obeys 903.11a.
fn take_unique_spell(deck: &mut Vec<String>, game_catalog: &Workload, skip: usize) -> String {
    let id = take_spell(deck, game_catalog, skip);
    deck.retain(|card| card != &id);
    id
}

fn four_seat_game(workload: &Workload, seed: u64) -> Game {
    let mut decks = Vec::new();
    for seat in 0..4 {
        let mut main = workload.deck.clone();
        let commander = take_unique_spell(&mut main, workload, 0);
        let companion = (seat % 2 == 1).then(|| take_unique_spell(&mut main, workload, 0));
        decks.push(SeatDeck {
            main,
            commanders: vec![commander],
            commander_colors: Vec::new(),
            companion,
            sideboard: Vec::new(),
            stickers: Vec::new(),
            circled: Vec::new(),
        });
    }
    Game::new(
        FormatConfig {
            player_count: 4,
            starting_life: Qty::from(40),
            commander: Some(CommanderRules::default()),
            ..FormatConfig::default()
        },
        decks,
        seed,
        workload.catalog.clone(),
    )
    .expect("game")
}

#[test]
fn every_candidate_is_legal_in_a_four_seat_commander_game() {
    let workload = Workload::new().expect("workload");
    let mut checked = 0u64;
    for seed in 0..3u64 {
        let mut game = four_seat_game(&workload, seed + 1);
        let mut rng = Rng::seed_from_u64(seed);
        for _ in 0..3000 {
            let request = game.advance();
            if matches!(request, DecisionRequest::GameOver(_)) {
                break;
            }
            let candidates = candidate_decisions(&game);
            assert!(!candidates.is_empty(), "no candidates for {request:?}");
            for c in &candidates {
                assert!(
                    is_legal(&game, c),
                    "illegal candidate {c:?} for {request:?}"
                );
                checked += 1;
            }
            let pick = rng.next_bounded(candidates.len() as u64) as usize;
            game.submit(candidates[pick].clone()).expect("submit");
            check_game_invariants(&game).expect("invariants");
        }
    }
    assert!(checked > 1000, "only {checked} candidates checked");
}

#[test]
fn bots_cast_commanders_and_take_companions() {
    let workload = Workload::new().expect("workload");
    let mut casts = 0u32;
    let mut companions = 0usize;
    for seed in 0..4u64 {
        let mut game = four_seat_game(&workload, seed + 100);
        let mut heuristic: Vec<HeuristicBot> = (0..4).map(|_| HeuristicBot::new()).collect();
        let mut random = RandomBot::new();
        let mut rng = Rng::seed_from_u64(seed);
        for step in 0..4000 {
            let request = game.advance();
            if matches!(request, DecisionRequest::GameOver(_)) {
                break;
            }
            let seat = request.seat().expect("seat");
            let decision: Decision = {
                let mut ctx = BotContext::lazy(seat, &request, &mut rng, &game);
                if seat.is_multiple_of(2) {
                    heuristic[seat].decide(&mut ctx)
                } else {
                    random.decide(&mut ctx)
                }
            };
            game.submit(decision)
                .unwrap_or_else(|e| panic!("seed {seed} step {step}: {e:?}"));
        }
        casts += game.commander_casts.iter().sum::<u32>();
        companions += game.companion_used.iter().filter(|u| **u).count();
    }
    assert!(casts > 0, "no bot cast a commander");
    assert!(companions > 0, "no bot took a companion");
}

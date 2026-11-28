use crate::bot::{Bot, BotContext, candidate_decisions};
use crate::bots::heuristic::HeuristicBot;
use mtg_core::decision::{Decision, DecisionRequest};
use mtg_core::game::{Game, GameStage};
use mtg_core::rng::Rng;

/// A bot that performs Monte Carlo rollouts using `Game::determinize` and `HeuristicBot`.
pub struct SearchBot {
    name: String,
    rollouts: usize,
    depth: u32,
}

impl Default for SearchBot {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchBot {
    /// Creates a SearchBot with default parameters (8 rollouts, depth 2).
    pub fn new() -> Self {
        Self {
            name: "search".to_string(),
            rollouts: 8,
            depth: 2,
        }
    }

    /// Creates a SearchBot with custom rollouts and search depth.
    pub fn with_params(rollouts: usize, depth: u32) -> Self {
        Self {
            name: format!("search(r{rollouts},d{depth})"),
            rollouts,
            depth,
        }
    }

    fn evaluate(&self, world: &Game, seat: usize) -> f64 {
        // Check game over / elimination
        let my_player = &world.players[seat];
        if my_player.lost {
            return -1000.0;
        }

        let opponents_lost = world
            .players
            .iter()
            .enumerate()
            .filter(|(s, _)| *s != seat)
            .all(|(_, p)| p.lost);
        if opponents_lost {
            return 1000.0;
        }

        let my_life = my_player.life.to_i64().unwrap_or(20) as f64;
        let opp_life_sum: f64 = world
            .players
            .iter()
            .enumerate()
            .filter(|(s, p)| *s != seat && !p.lost)
            .map(|(_, p)| p.life.to_i64().unwrap_or(20) as f64)
            .sum();

        let my_cards = my_player.hand.total_count().to_usize().unwrap_or(0) as f64;
        let opp_cards_sum: f64 = world
            .players
            .iter()
            .enumerate()
            .filter(|(s, p)| *s != seat && !p.lost)
            .map(|(_, p)| p.hand.total_count().to_usize().unwrap_or(0) as f64)
            .sum();

        let mut my_board_pt = 0.0;
        let mut opp_board_pt = 0.0;
        let mut my_lands = 0.0;
        let mut opp_lands = 0.0;

        for g in &world.battlefield.groups {
            let ctrl = world.effective_controller(g);
            let chars = world.compute_characteristics(g);
            let is_creature = chars
                .card_types
                .contains(&mtg_ir::card_type::CardType::Creature);
            let is_land = chars
                .card_types
                .contains(&mtg_ir::card_type::CardType::Land);

            let qty = g.qty.to_usize().unwrap_or(1) as f64;

            if is_creature {
                let p = chars.power.unwrap_or(0) as f64;
                let t = chars.toughness.unwrap_or(0) as f64;
                let val = (p * 3.0 + t * 2.0) * qty;
                if ctrl == seat {
                    my_board_pt += val;
                } else {
                    opp_board_pt += val;
                }
            } else if is_land {
                if ctrl == seat {
                    my_lands += qty;
                } else {
                    opp_lands += qty;
                }
            }
        }

        (my_life * 2.0 - opp_life_sum * 1.5)
            + (my_cards * 3.0 - opp_cards_sum * 1.5)
            + (my_board_pt - opp_board_pt)
            + (my_lands * 1.0 - opp_lands * 0.5)
    }

    fn rollout(
        &self,
        mut world: Game,
        seat: usize,
        candidate: &Decision,
        rollout_rng: &mut Rng,
    ) -> f64 {
        // 1. Submit the candidate decision
        if world.submit(candidate.clone()).is_err() {
            return -500.0;
        }

        let start_turn = world.turn_number;
        let max_turn = start_turn + self.depth;
        let max_decisions = 60; // Cap rollout length
        let mut decisions_run = 0;

        let mut heuristic = HeuristicBot::new();

        while !matches!(world.stage, GameStage::Over(_))
            && world.turn_number < max_turn
            && decisions_run < max_decisions
        {
            let req = world.advance();
            if let DecisionRequest::GameOver(_) = req {
                break;
            }

            let Some(acting_seat) = req.seat() else {
                break;
            };

            let candidates = candidate_decisions(&world);
            if candidates.is_empty() {
                break;
            }

            let view = world.seat_view(acting_seat);
            let mut ctx =
                BotContext::new(acting_seat, &view, &req, rollout_rng, &candidates, &world);
            let choice = heuristic.decide(&mut ctx);

            if world.submit(choice).is_err() {
                // If heuristic choice failed for any reason, try candidates[0]
                if world.submit(candidates[0].clone()).is_err() {
                    break;
                }
            }
            decisions_run += 1;
        }

        self.evaluate(&world, seat)
    }
}

impl Bot for SearchBot {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn decide(&mut self, ctx: &mut BotContext<'_>) -> Decision {
        let candidates = ctx.candidate_decisions().to_vec();
        if candidates.is_empty() {
            return Decision::PassPriority;
        }
        if candidates.len() == 1 {
            return candidates[0].clone();
        }

        // Fast paths for obvious moves
        if let DecisionRequest::PayMana {
            can_auto_pay: true, ..
        } = ctx.request()
            && let Some(auto) = candidates
                .iter()
                .find(|d| matches!(d, Decision::PayMana { auto: true }))
        {
            return auto.clone();
        }
        if let Some(land) = candidates
            .iter()
            .find(|d| matches!(d, Decision::PlayLand { .. }))
        {
            return land.clone();
        }

        let seat = ctx.seat();
        let mut best_score = f64::NEG_INFINITY;
        let mut best_candidate = candidates[0].clone();

        // Sample seeds for rollouts using ctx.rng()
        let rollout_seeds: Vec<u64> = (0..self.rollouts).map(|_| ctx.rng().next_u64()).collect();

        for cand in &candidates {
            let mut total_score = 0.0;
            for &seed in &rollout_seeds {
                let mut rollout_rng = Rng::seed_from_u64(seed);
                let world = ctx.sample_world();
                let score = self.rollout(world, seat, cand, &mut rollout_rng);
                total_score += score;
            }

            let mean_score = total_score / (self.rollouts as f64);
            if mean_score > best_score {
                best_score = mean_score;
                best_candidate = cand.clone();
            }
        }

        best_candidate
    }
}

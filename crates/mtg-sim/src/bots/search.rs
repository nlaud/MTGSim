use crate::bot::{Bot, BotContext, candidate_decisions};
use crate::bots::heuristic::HeuristicBot;
use mtg_core::decision::{Decision, DecisionRequest};
use mtg_core::game::{Game, GameStage};
use mtg_core::rng::Rng;

/// Mean score advantage a candidate needs over the heuristic recommendation to replace it.
const SWITCH_MARGIN: f64 = 3.0;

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

        // Also evaluate creature spells on the stack
        for run in &world.stack.runs {
            if let mtg_core::object::ObjectKind::Card(cid) = &run.state.kind
                && let Some(def) = world.catalog.get(cid)
                && def
                    .card_types
                    .contains(&mtg_ir::card_type::CardType::Creature)
            {
                let p = def.faces.first().and_then(|f| f.power).unwrap_or(0) as f64;
                let t = def.faces.first().and_then(|f| f.toughness).unwrap_or(0) as f64;
                let val = (p * 3.0 + t * 2.0) * (run.qty.to_usize().unwrap_or(1) as f64);
                if run.state.owner.0 == seat {
                    my_board_pt += val;
                } else {
                    opp_board_pt += val;
                }
            }
        }

        (my_life * 1.5 - opp_life_sum * 1.5)
            + (my_cards * 0.5 - opp_cards_sum * 0.5)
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
        let max_turn = start_turn + self.depth.max(2);
        let max_decisions = 8; // Cap rollout decisions to keep search cheap and under 50ms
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
                let fallback = candidates
                    .iter()
                    .find(|d| !matches!(d, Decision::CancelCast))
                    .unwrap_or(&candidates[0]);
                if world.submit(fallback.clone()).is_err() {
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

        // Fast paths for obvious or low-variance decisions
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

        let mut heuristic = HeuristicBot::new();
        let heuristic_choice = heuristic.decide(ctx);

        // Only the decisions that shape the game plan are searched; the rest follow the heuristic.
        if !matches!(
            ctx.request(),
            DecisionRequest::Priority { .. }
                | DecisionRequest::DeclareAttackers { .. }
                | DecisionRequest::DeclareBlockers { .. }
        ) {
            return heuristic_choice;
        }

        // Baseline candidate 0 is always the heuristic recommendation
        let mut candidates_to_evaluate = vec![heuristic_choice.clone()];

        // Add up to 2 alternative candidate decisions to evaluate
        for c in &candidates {
            if candidates_to_evaluate.len() >= 3 {
                break;
            }
            if matches!(c, Decision::PassPriority | Decision::CastSpell { .. })
                && !candidates_to_evaluate.contains(c)
            {
                candidates_to_evaluate.push(c.clone());
            }
        }
        for c in &candidates {
            if candidates_to_evaluate.len() >= 3 {
                break;
            }
            if !matches!(c, Decision::CancelCast) && !candidates_to_evaluate.contains(c) {
                candidates_to_evaluate.push(c.clone());
            }
        }

        let seat = ctx.seat();
        let num_cands = candidates_to_evaluate.len();
        let mut total_scores = vec![0.0; num_cands];

        // Reuse one sampled world per rollout across all candidates
        for _ in 0..self.rollouts {
            let base_world = ctx.sample_world();
            let r_seed = ctx.rng().next_u64();

            for (c_idx, cand) in candidates_to_evaluate.iter().enumerate() {
                // Common random numbers: every candidate sees the same rollout randomness.
                let mut rollout_rng = Rng::seed_from_u64(r_seed);
                let world = base_world.clone();
                let score = self.rollout(world, seat, cand, &mut rollout_rng);
                total_scores[c_idx] += score;
            }
        }

        let mut best_idx = 0;
        let mut best_score = total_scores[0] / (self.rollouts as f64);
        for (c_idx, &score_sum) in total_scores.iter().enumerate().skip(1) {
            let mean = score_sum / (self.rollouts as f64);
            // Require a clear margin above the heuristic baseline to switch
            if mean > best_score + SWITCH_MARGIN {
                best_score = mean;
                best_idx = c_idx;
            }
        }

        candidates_to_evaluate[best_idx].clone()
    }
}

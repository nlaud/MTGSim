//! Winning, losing and drawing the game by effect (rules 104.2b, 104.3d, 104.3e, 104.3f and
//! 104.4c).

use crate::GameOver;
use crate::decision::DecisionRequest;
use crate::game::*;
use mtg_ir::effect::GameResultKind;
use mtg_ir::obj_ref::CounterKind;

/// A player with this many poison counters loses the game (rule 104.3d).
const POISON_LIMIT: i64 = 10;

impl Game {
    /// Ends the game with this result. Every face-down object is revealed then (rule 708.9).
    pub(crate) fn end_game(&mut self, result: GameOver) -> DecisionRequest {
        self.reveal_face_down_objects(None);
        self.stage = GameStage::Over(result.clone());
        let request = DecisionRequest::GameOver(result);
        self.pending_request = Some(request.clone());
        request
    }

    /// Carries out an effect that says how the game ends for the given players.
    pub(crate) fn apply_game_result(&mut self, seats: &[usize], result: GameResultKind) {
        match result {
            GameResultKind::Win => {
                // A win is settled with the state-based actions, so that a player who would
                // both win and lose at the same time loses (rule 104.3f).
                for &seat in seats {
                    self.players[seat].won_game = true;
                }
            }
            GameResultKind::Lose => self.lose_game(seats, "An effect said so".to_string()),
            GameResultKind::Draw => {
                if matches!(self.stage, GameStage::Over(_)) {
                    return;
                }
                self.end_game(GameOver {
                    winner: None,
                    reason: "Game drawn: an effect said so.".to_string(),
                });
            }
        }
    }

    /// The given players lose the game together, and leave it when it goes on (rule 104.5).
    pub(crate) fn lose_game(&mut self, seats: &[usize], reason: String) {
        let mut lost = Vec::new();
        for &seat in seats {
            if !self.players[seat].lost {
                self.players[seat].lost = true;
                self.log_events.push(LogEvent::PlayerLoss {
                    seat,
                    reason: reason.clone(),
                });
                lost.push(seat);
            }
        }
        if self.players.iter().filter(|p| !p.lost).count() >= 2 {
            for seat in lost {
                self.player_leaves_game(seat);
            }
        }
    }

    /// The game-ending state-based actions that are not about life or the library: pending wins
    /// and too many poison counters. Returns whether a player lost.
    pub(crate) fn check_game_end_actions(&mut self) -> bool {
        let mut changed = false;
        let poisoned: Vec<usize> = self
            .players
            .iter()
            .filter(|p| {
                !p.lost
                    && p.counters
                        .get(&CounterKind::Poison)
                        .is_some_and(|n| *n >= crate::qty::Qty::from(POISON_LIMIT))
            })
            .map(|p| p.seat)
            .collect();
        if !poisoned.is_empty() {
            self.lose_game(&poisoned, "Ten or more poison counters".to_string());
            changed = true;
        }
        let winners: Vec<usize> = self
            .players
            .iter()
            .filter(|p| p.won_game)
            .map(|p| p.seat)
            .collect();
        for seat in winners {
            self.players[seat].won_game = false;
            if self.players[seat].lost {
                continue;
            }
            let others: Vec<usize> = self
                .players
                .iter()
                .filter(|p| p.seat != seat && !p.lost)
                .map(|p| p.seat)
                .collect();
            if !others.is_empty() {
                self.lose_game(&others, "Another player won".to_string());
                changed = true;
            }
        }
        changed
    }
}

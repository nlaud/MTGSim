use crate::GameOver;
use crate::decision::DecisionRequest;
use crate::game::*;
use mtg_ir::effect::GameResultKind;
use mtg_ir::obj_ref::CounterKind;
use std::collections::HashSet;

const POISON_LIMIT: i64 = 10;

#[derive(Clone, Debug)]
pub struct EliminationOrder {
    player_count: usize,
    eliminated: HashSet<usize>,
    history: Vec<Vec<usize>>,
}

impl EliminationOrder {
    pub fn new(player_count: usize) -> Self {
        Self {
            player_count,
            eliminated: HashSet::new(),
            history: Vec::new(),
        }
    }

    pub(crate) fn observe_players(&mut self, players: &[PlayerState]) {
        let mut newly_lost = Vec::new();
        for (seat, p) in players.iter().enumerate() {
            if p.lost && self.eliminated.insert(seat) {
                newly_lost.push(seat);
            }
        }
        if !newly_lost.is_empty() {
            self.history.push(newly_lost);
        }
    }

    pub fn observe(&mut self, game: &Game) {
        self.observe_players(&game.players);
    }

    pub fn placements(&self) -> Vec<u8> {
        let alive: Vec<usize> = (0..self.player_count)
            .filter(|s| !self.eliminated.contains(s))
            .collect();
        calculate_placements(self.player_count, &alive, &self.history)
    }
}

pub fn calculate_placements(
    player_count: usize,
    alive: &[usize],
    elimination_history: &[Vec<usize>],
) -> Vec<u8> {
    let mut placements = vec![1u8; player_count];
    for &seat in alive {
        if seat < player_count {
            placements[seat] = 1;
        }
    }
    let mut next_rank = 1 + alive.len() as u8;
    for group in elimination_history.iter().rev() {
        for &seat in group {
            if seat < player_count {
                placements[seat] = next_rank;
            }
        }
        next_rank = next_rank.saturating_add(group.len() as u8);
    }
    placements
}

impl Game {
    pub(crate) fn end_game(&mut self, result: GameOver) -> DecisionRequest {
        self.reveal_face_down_objects(None);
        self.stage = GameStage::Over(result.clone());
        let request = DecisionRequest::GameOver(result);
        self.pending_request = Some(request.clone());
        request
    }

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
                if self.is_over() {
                    return;
                }
                self.end_game(GameOver {
                    winner: None,
                    reason: "Game drawn: an effect said so.".to_string(),
                });
            }
        }
    }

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

    pub(crate) fn lose_poisoned_and_beaten_players(&mut self) -> Vec<usize> {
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
        }
        let mut losers = poisoned;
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
                losers.extend(others);
            }
        }
        losers
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FormatConfig, SeatDeck, SimpleCatalog};
    use std::sync::Arc;

    fn three_seat_game() -> Game {
        let config = FormatConfig {
            player_count: 3,
            starting_hand_size: 0,
            ..FormatConfig::default()
        };
        Game::new(
            config,
            SeatDeck::from_mains(vec![Vec::new(); 3]),
            1,
            Arc::new(SimpleCatalog::new()),
        )
        .expect("game")
    }

    #[test]
    fn seats_place_by_the_order_they_left_the_game() {
        let mut game = three_seat_game();
        assert_eq!(game.placements(), vec![1, 1, 1]);
        game.lose_game(&[2], "lost".to_string());
        game.advance();
        assert_eq!(game.placements(), vec![1, 1, 3]);
        game.lose_game(&[0], "lost".to_string());
        game.advance();
        assert_eq!(game.placements(), vec![2, 1, 3]);

        let mut tied = three_seat_game();
        tied.lose_game(&[0, 1], "lost together".to_string());
        tied.advance();
        assert_eq!(tied.placements(), vec![2, 2, 1]);
    }
}

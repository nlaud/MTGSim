//! Flipping a coin (rule 705).

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::qty::Qty;
use crate::replacement::collect_active_replacement_effects;
use crate::resolution::ResolutionContext;
use mtg_ir::effect::{CoinSide, Effect};
use mtg_ir::replacement::ReplacementKind;

/// A coin flip waiting for its flipping player to call heads or tails (rule 705.2).
#[derive(Clone, Debug)]
pub struct PendingCoinFlip {
    pub flipper: usize,
    pub on_win: Vec<Effect>,
    pub on_lose: Vec<Effect>,
    pub on_heads: Vec<Effect>,
    pub on_tails: Vec<Effect>,
}

impl Game {
    /// Starts flipping a coin for `flipper` (rule 705.2).
    ///
    /// If `check_face_only` is true, no player calls heads or tails and no player wins or loses
    /// (unless an effect overrides it per rule 705.3). Otherwise, asks `flipper` to call.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn begin_coin_flip(
        &mut self,
        flipper: usize,
        check_face_only: bool,
        on_win: &[Effect],
        on_lose: &[Effect],
        on_heads: &[Effect],
        on_tails: &[Effect],
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        if check_face_only {
            self.finish_coin_flip(
                flipper, None, on_win, on_lose, on_heads, on_tails, controller, context,
            );
            return;
        }
        let asker = self.stack_group_asker(context.source);
        context.pending_coin_flip = Some(PendingCoinFlip {
            flipper,
            on_win: on_win.to_vec(),
            on_lose: on_lose.to_vec(),
            on_heads: on_heads.to_vec(),
            on_tails: on_tails.to_vec(),
        });
        self.pending_request = Some(DecisionRequest::CallCoinFlip {
            seat: flipper,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    /// Applies the player's heads-or-tails call and finishes the coin flip (rule 705.2).
    pub(crate) fn apply_call_coin_flip(&mut self, side: CoinSide) -> Result<(), DecisionError> {
        if !matches!(
            self.pending_request,
            Some(DecisionRequest::CallCoinFlip { .. })
        ) {
            return Err(DecisionError::InvalidDecision(
                "Not calling a coin flip".to_string(),
            ));
        }
        let Some(mut res) = self.pending_resolution.take() else {
            return Err(DecisionError::InvalidDecision(
                "No resolution is waiting for a coin flip".to_string(),
            ));
        };
        let Some(pending) = res.context.pending_coin_flip.take() else {
            self.pending_resolution = Some(res);
            return Err(DecisionError::InvalidDecision(
                "No coin flip is pending".to_string(),
            ));
        };
        self.decision_log.push(Decision::CallCoinFlip { side });
        self.pending_request = None;
        self.finish_coin_flip(
            pending.flipper,
            Some(side),
            &pending.on_win,
            &pending.on_lose,
            &pending.on_heads,
            &pending.on_tails,
            res.controller,
            &mut res.context,
        );
        self.pending_resolution = Some(res);
        self.continue_resolution();
        self.release_pins();
        Ok(())
    }

    /// Completes a coin flip, applying rule 705.3 result/win overrides and running outcome effects.
    #[allow(clippy::too_many_arguments)]
    fn finish_coin_flip(
        &mut self,
        flipper: usize,
        call: Option<CoinSide>,
        on_win: &[Effect],
        on_lose: &[Effect],
        on_heads: &[Effect],
        on_tails: &[Effect],
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let mut result = if self.rng.next_roll(2) == 0 {
            CoinSide::Heads
        } else {
            CoinSide::Tails
        };
        let mut forced_win = false;

        // Rule 705.3: an effect may state that a coin flip has a certain result and/or that a
        // player wins it, ignoring the actual result and potentially winning a flip that could not
        // otherwise be won.
        let active = collect_active_replacement_effects(self, None);
        for rec in &active {
            if let ReplacementKind::CoinFlip {
                player,
                result: forced_res,
                win,
            } = &rec.effect.kind
            {
                if self.matches_player_filter(player, rec.controller, flipper) {
                    if let Some(side) = forced_res {
                        result = *side;
                    }
                    if *win {
                        forced_win = true;
                    }
                }
            }
        }

        let won = if forced_win {
            Some(true)
        } else {
            call.map(|c| c == result)
        };

        self.log_events.push(crate::game::LogEvent::CoinFlip {
            seat: flipper,
            result,
            won,
        });
        self.game_events.push(GameEvent {
            kind: GameEventKind::FlipsCoin {
                player: flipper,
                result,
                won,
            },
            qty: Qty::ONE,
        });

        match won {
            Some(true) => {
                for eff in on_win {
                    self.execute_effect(eff, controller, context);
                }
            }
            Some(false) => {
                for eff in on_lose {
                    self.execute_effect(eff, controller, context);
                }
            }
            None => {}
        }

        let face_effects = match result {
            CoinSide::Heads => on_heads,
            CoinSide::Tails => on_tails,
        };
        for eff in face_effects {
            self.execute_effect(eff, controller, context);
        }
    }
}

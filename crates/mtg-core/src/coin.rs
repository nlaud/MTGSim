use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::qty::Qty;
use crate::replacement::collect_active_replacement_effects;
use crate::resolution::{PendingResolutionChoice, ResolutionContext};
use mtg_ir::effect::{CoinSide, Effect};
use mtg_ir::replacement::ReplacementKind;

#[derive(Clone, Debug)]
pub struct PendingCoinFlip {
    pub flipper: usize,
    pub on_win: Vec<Effect>,
    pub on_lose: Vec<Effect>,
    pub on_heads: Vec<Effect>,
    pub on_tails: Vec<Effect>,
    pub activity_branches: Vec<String>,
}

impl Game {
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
            let branches = if context.activity_tracker.is_some() {
                context.activity_branches.clone()
            } else {
                Vec::new()
            };
            self.finish_coin_flip(
                flipper, None, on_win, on_lose, on_heads, on_tails, branches, controller, context,
            );
            return;
        }
        let asker = self.stack_group_asker(context.source);
        context.pending = Some(PendingResolutionChoice::CoinFlip(PendingCoinFlip {
            flipper,
            on_win: on_win.to_vec(),
            on_lose: on_lose.to_vec(),
            on_heads: on_heads.to_vec(),
            on_tails: on_tails.to_vec(),
            activity_branches: if context.activity_tracker.is_some() {
                context.activity_branches.clone()
            } else {
                Vec::new()
            },
        }));
        self.pending_request = Some(DecisionRequest::CallCoinFlip {
            seat: flipper,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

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
        let Some(pending) = res.context.take_coin_flip() else {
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
            pending.activity_branches,
            res.controller,
            &mut res.context,
        );
        self.pending_resolution = Some(res);
        self.continue_resolution();
        self.release_pins();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_coin_flip(
        &mut self,
        flipper: usize,
        call: Option<CoinSide>,
        on_win: &[Effect],
        on_lose: &[Effect],
        on_heads: &[Effect],
        on_tails: &[Effect],
        activity_branches: Vec<String>,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let mut result = self.rng.flip_coin();
        let mut forced_win = false;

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

        let track = context.activity_tracker.is_some();
        let saved_branches =
            track.then(|| std::mem::replace(&mut context.activity_branches, activity_branches));
        match won {
            Some(true) => {
                if track {
                    context.activity_branches.push("coin(win)".to_string());
                }
                for eff in on_win {
                    self.execute_effect(eff, controller, context);
                }
                if track {
                    context.activity_branches.pop();
                }
            }
            Some(false) => {
                if track {
                    context.activity_branches.push("coin(lose)".to_string());
                }
                for eff in on_lose {
                    self.execute_effect(eff, controller, context);
                }
                if track {
                    context.activity_branches.pop();
                }
            }
            None => {}
        }

        let (face_label, face_effects) = match result {
            CoinSide::Heads => ("coin(heads)", on_heads),
            CoinSide::Tails => ("coin(tails)", on_tails),
        };
        if track && !face_effects.is_empty() {
            context.activity_branches.push(face_label.to_string());
        }
        for eff in face_effects {
            self.execute_effect(eff, controller, context);
        }
        if track && !face_effects.is_empty() {
            context.activity_branches.pop();
        }
        if let Some(prev) = saved_branches {
            context.activity_branches = prev;
        }
    }
}

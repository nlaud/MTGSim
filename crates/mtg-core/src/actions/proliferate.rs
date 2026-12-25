use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use mtg_ir::effect::Effect;
use std::collections::HashSet;

impl Game {
    pub(crate) fn action_proliferate(
        &mut self,
        _eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let permanent_options: Vec<(GroupId, Qty)> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| g.state.has_counters())
            .map(|g| (g.id, g.qty.clone()))
            .collect();
        let player_options: Vec<usize> = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.lost && p.counters.values().any(|n| *n > Qty::ZERO))
            .map(|(seat, _)| seat)
            .collect();
        if permanent_options.is_empty() && player_options.is_empty() {
            self.game_events.push(GameEvent {
                kind: GameEventKind::Proliferate { player: controller },
                qty: Qty::ONE,
            });
            return;
        }
        let asker = self.stack_group_asker(context.source);
        context.pending = Some(PendingResolutionChoice::Proliferate { controller });
        self.pending_request = Some(DecisionRequest::ChooseProliferate {
            seat: controller,
            permanent_options,
            player_options,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    pub(crate) fn apply_choose_proliferate(
        &mut self,
        permanents: Vec<(GroupId, Qty)>,
        players: Vec<usize>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseProliferate {
            permanent_options,
            player_options,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "No proliferate choice is pending".into(),
            ));
        };
        let mut seen_perms = HashSet::new();
        for (gid, qty) in &permanents {
            let fits = qty.is_positive()
                && permanent_options
                    .iter()
                    .any(|(option, pile)| option == gid && qty <= pile);
            if !fits || !seen_perms.insert(*gid) {
                return Err(DecisionError::InvalidDecision(
                    "Invalid permanent chosen for proliferate".into(),
                ));
            }
        }
        let mut seen_players = HashSet::new();
        for seat in &players {
            if !player_options.contains(seat) || !seen_players.insert(*seat) {
                return Err(DecisionError::InvalidDecision(
                    "Invalid player chosen for proliferate".into(),
                ));
            }
        }
        let Some(mut res) = self.pending_resolution.take() else {
            return Err(DecisionError::InvalidDecision(
                "No pending resolution for proliferate".into(),
            ));
        };
        let controller = match res.context.pending.take() {
            Some(PendingResolutionChoice::Proliferate { controller }) => controller,
            other => {
                res.context.pending = other;
                self.pending_resolution = Some(res);
                return Err(DecisionError::InvalidDecision(
                    "Unexpected pending choice for proliferate".into(),
                ));
            }
        };
        self.pending_request = None;
        self.decision_log.push(Decision::ChooseProliferate {
            permanents: permanents.clone(),
            players: players.clone(),
        });
        for (gid, qty) in permanents {
            let chosen = self.split_from_pile(gid, &qty);
            let Some((holder, kinds)) = self.battlefield.find(chosen).map(|g| {
                (
                    self.effective_controller(g),
                    g.state.counters.keys().copied().collect::<Vec<_>>(),
                )
            }) else {
                continue;
            };
            for counter in kinds {
                self.apply_and_execute_event(PendingEvent::PutCounters {
                    object: chosen,
                    controller: holder,
                    counter,
                    count: Qty::from(self.counters_put_factor(controller, counter)),
                    qty: qty.clone(),
                });
            }
        }
        for seat in players {
            let kinds: Vec<_> = self.players[seat]
                .counters
                .iter()
                .filter(|(_, n)| **n > Qty::ZERO)
                .map(|(k, _)| *k)
                .collect();
            for counter in kinds {
                self.give_player_counters(seat, counter, &Qty::ONE);
            }
        }
        self.game_events.push(GameEvent {
            kind: GameEventKind::Proliferate { player: controller },
            qty: Qty::ONE,
        });
        self.pending_resolution = Some(res);
        self.resume_resolution_after_choice();
        Ok(())
    }
}

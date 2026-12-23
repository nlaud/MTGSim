use crate::continuous::{ContinuousEffectRecord, EffectId};
use crate::game::Game;
use crate::object::GroupId;
use crate::resolution::ResolutionContext;
use crate::turn::{Phase, Step};
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::Effect;
use std::collections::HashSet;

impl Game {
    pub fn deciding_seat(&self, seat: usize) -> usize {
        self.player_control
            .get(seat)
            .copied()
            .flatten()
            .unwrap_or(seat)
    }

    pub fn request_decider(&self) -> Option<usize> {
        self.pending_request
            .as_ref()
            .and_then(|r| r.seat())
            .map(|s| self.deciding_seat(s))
    }

    pub(crate) fn end_effects_of_lost_sources(&mut self) {
        let ended: Vec<ContinuousEffectRecord> = self
            .continuous_effects
            .iter()
            .filter(|e| {
                e.lasts_while_controlled()
                    && self
                        .battlefield
                        .find(e.source)
                        .is_none_or(|g| self.effective_controller(g) != e.controller)
                    || e.duration == EffectDuration::WhileSourceExiled
                        && self.exile.find(e.source).is_none()
            })
            .cloned()
            .collect();
        self.end_effects(&ended);
    }

    pub(crate) fn end_effects(&mut self, ended: &[ContinuousEffectRecord]) {
        if ended.is_empty() {
            return;
        }
        let ids: HashSet<EffectId> = ended.iter().map(|e| e.id).collect();
        let control: HashSet<EffectId> = ended
            .iter()
            .filter(|e| matches!(e.modification, ContinuousModification::ChangeController(_)))
            .map(|e| e.id)
            .collect();
        let gone_cards: HashSet<GroupId> = ended
            .iter()
            .filter(|e| e.duration == EffectDuration::WhileSourceExiled)
            .map(|e| e.source)
            .collect();
        self.continuous_effects.retain(|e| !ids.contains(&e.id));
        for group in self.permanents_even_phased_out() {
            let effects = &mut group.state.applied_effects;
            if effects.iter().any(|id| control.contains(id)) {
                group.state.summoning_sick = true;
            }
            effects.retain(|id| !ids.contains(id));
            group
                .state
                .encoded_by
                .retain(|card| !gone_cards.contains(card));
        }
        self.bump_characteristics_generation();
    }

    pub(crate) fn action_control_player(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let Effect::ControlPlayer { player } = eff else {
            return;
        };
        let n = self.players.len();
        if self.pending_player_control.len() < n {
            self.pending_player_control.resize(n, None);
        }
        for p in self.eval_context_player(player, controller, context) {
            self.pending_player_control[p] = (p != controller).then_some(controller);
        }
    }

    pub fn begin_player_control(&mut self) {
        let n = self.players.len();
        self.player_control = vec![None; n];
        if self.pending_player_control.len() < n {
            self.pending_player_control.resize(n, None);
        }
        let active = self.active_player;
        if let Some(controller) = self.pending_player_control[active].take()
            && !self.players[controller].lost
        {
            self.player_control[active] = Some(controller);
        }
    }

    pub(crate) fn action_end_turn_or_phase(&mut self, combat_only: bool) {
        if combat_only && self.phase != Phase::Combat {
            return;
        }
        self.pending_triggers.clear();
        self.game_events.clear();
        let on_stack: Vec<_> = self.stack.drain_top_to_bottom();
        for group in on_stack {
            if group.state.is_copy
                || matches!(group.state.kind, crate::object::ObjectKind::Ability(_))
            {
                continue;
            }
            let mut state = group.state;
            state.become_new_object();
            let gid = self.gen_group_id();
            self.exile
                .insert(state, group.qty, crate::PilePin::Unpinned, gid);
        }
        self.pending_resolution = None;
        self.pending_die_roll = None;
        for g in &mut self.battlefield.groups {
            g.state.attacking = None;
            g.state.unblocked = false;
            g.state.band = None;
            g.state.blocking = None;
        }
        self.attacks.clear();
        self.combat_defenders_by_attacker.clear();
        self.bump_characteristics_generation();
        if combat_only {
            self.phase = Phase::PostCombatMain;
            self.step = Step::PostCombatMain;
        } else {
            self.phase = Phase::Ending;
            self.step = Step::Cleanup;
        }
        self.consecutive_passes = 0;
        self.priority_player = None;
    }
}

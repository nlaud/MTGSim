//! Controlling another player (rule 724) and ending turns and phases (rule 725).

use crate::game::Game;
use crate::resolution::ResolutionContext;
use crate::turn::{Phase, Step};
use mtg_ir::effect::Effect;

impl Game {
    /// Who makes the choices of a player: the player who controls them this turn, else the
    /// player themselves (rule 724.5).
    pub fn deciding_seat(&self, seat: usize) -> usize {
        self.player_control
            .get(seat)
            .copied()
            .flatten()
            .unwrap_or(seat)
    }

    /// The player who has to answer the pending request.
    pub fn request_decider(&self) -> Option<usize> {
        self.pending_request
            .as_ref()
            .and_then(|r| r.seat())
            .map(|s| self.deciding_seat(s))
    }

    /// The effect that lets a player control another one applies to the next turn the
    /// affected player actually takes (rules 724.1 and 724.1b); the newest effect wins
    /// (rule 724.1a), and one that gives a player control of themselves means no control
    /// (rule 724.9).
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

    /// At the start of a turn the control of its active player that was waiting takes hold, and
    /// the control of the turn before ends (rule 724.1).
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

    /// An effect ends the turn (rule 725.1) or the combat phase (rule 725.2): triggers that
    /// have not gone on the stack are forgotten, the stack is exiled, no player gets priority, and
    /// the game skips ahead.
    pub(crate) fn action_end_turn_or_phase(&mut self, combat_only: bool) {
        if combat_only && self.phase != Phase::Combat {
            // Rule 725.2g: nothing happens outside a combat phase.
            return;
        }
        // Rules 725.1a and 725.2a.
        self.pending_triggers.clear();
        self.game_events.clear();
        // Rules 725.1b and 725.2b: every object on the stack is exiled, and what is not a card
        // ceases to exist.
        let on_stack: Vec<_> = self.stack.runs.drain(..).collect();
        for group in on_stack {
            if group.state.is_copy
                || matches!(group.state.kind, crate::object::ObjectKind::Ability(_))
            {
                continue;
            }
            let mut state = group.state;
            state.become_new_object();
            let gid = self.gen_group_id();
            self.exile.insert(state, group.qty, false, gid);
        }
        self.pending_resolution = None;
        // Rules 725.1d and 725.2d: creatures leave combat.
        for g in &mut self.battlefield.groups {
            g.state.attacking = None;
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
        // No player gets priority during this process (rules 725.1f and 725.2f).
        self.consecutive_passes = 0;
        self.priority_player = None;
    }
}

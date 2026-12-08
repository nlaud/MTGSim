//! Restarting the game (rule 728).

use crate::game::{Game, GameStage, LogEvent};
use crate::object::{GroupId, ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::replay::SeatDeck;
use crate::resolution::ResolutionContext;
use mtg_ir::effect::Effect;

/// A restart that waits for the effect that started it to finish (rule 728.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingRestart {
    /// The controller of the spell or ability that restarts the game: the new starting player
    /// (rule 728.1a).
    pub controller: usize,
    /// The cards the effect leaves in exile: they are not in their owner's deck as the new game
    /// begins (rule 728.5). Each is the card, its owner and the commander slot it had.
    pub exempt: Vec<(String, usize, Option<usize>)>,
    /// Whether those cards are put onto the battlefield under the controller's control as the
    /// new game's first turn begins (rule 728.4).
    pub then_battlefield: bool,
}

impl Game {
    /// "Restart the game": the effect waits until the object that made it has finished
    /// resolving, then the game starts over (rules 728.1 and 728.4).
    pub(crate) fn action_restart_game(
        &mut self,
        eff: &Effect,
        controller: usize,
        _context: &mut ResolutionContext,
    ) {
        let Effect::RestartGame {
            leave_in_exile,
            then_battlefield,
        } = eff
        else {
            return;
        };
        let mut exempt = Vec::new();
        if let Some(filter) = leave_in_exile {
            for group in &self.exile.groups {
                let ObjectKind::Card(id) = &group.state.kind else {
                    continue;
                };
                if self.state_matches_filter(&group.state, filter, controller) {
                    for _ in 0..group.qty.to_usize().unwrap_or(1) {
                        exempt.push((id.clone(), group.state.owner.0, group.state.commander));
                    }
                }
            }
        }
        self.pending_restart = Some(PendingRestart {
            controller,
            exempt,
            then_battlefield: *then_battlefield,
        });
    }

    /// Every card each player owns, wherever it is: the cards involved in the game that
    /// restarts (rule 728.2).
    fn owned_cards_by_seat(&self) -> Vec<Vec<String>> {
        let n = self.players.len();
        let mut owned: Vec<Vec<String>> = vec![Vec::new(); n];
        let mut count = |state: &ObjectState, qty: &Qty| {
            if state.is_copy {
                return;
            }
            if let ObjectKind::Card(id) = &state.kind
                && state.owner.0 < n
            {
                for _ in 0..qty.to_usize().unwrap_or(1) {
                    owned[state.owner.0].push(id.clone());
                }
            }
        };
        for player in &self.players {
            for g in &player.library.runs {
                count(&g.state, &g.qty);
            }
            for g in &player.hand.groups {
                count(&g.state, &g.qty);
            }
            for g in &player.graveyard.runs {
                count(&g.state, &g.qty);
            }
        }
        for g in &self.battlefield.groups {
            count(&g.state, &g.qty);
        }
        for g in &self.exile.groups {
            count(&g.state, &g.qty);
        }
        for g in &self.command.groups {
            count(&g.state, &g.qty);
        }
        for g in &self.stack.runs {
            count(&g.state, &g.qty);
        }
        for g in &self.outside_game.groups {
            count(&g.state, &g.qty);
        }
        for (seat, deck) in self.attraction_decks.iter().enumerate() {
            for state in deck {
                if let ObjectKind::Card(id) = &state.kind
                    && seat < n
                {
                    owned[seat].push(id.clone());
                }
            }
        }
        owned
    }

    /// Ends this game and starts a new one with the same players and cards (rules 728.1
    /// and 728.2). The player who controlled the effect starts. Any player whose library holds
    /// fewer cards than the opening hand loses at the first state-based action check
    /// (rule 728.3).
    pub(crate) fn perform_restart(&mut self) {
        let Some(restart) = self.pending_restart.take() else {
            return;
        };
        let n = self.players.len();
        let owned = self.owned_cards_by_seat();
        let mut seat_decks = Vec::with_capacity(n);
        for (seat, owned_by_seat) in owned.iter().enumerate() {
            // The deck the game began with, plus any card of this player that was not in it.
            let mut base: Vec<String> = self.decks[seat].clone();
            base.extend(self.commanders[seat].iter().cloned());
            base.extend(self.companions[seat].iter().cloned());
            // Dungeon cards go back outside the game with what is left of the sideboard. A card
            // brought in from the sideboard stays in the game (rule 728.2).
            let mut sideboard = self.players[seat].sideboard.clone();
            sideboard.extend(self.players[seat].dungeons_outside.iter().cloned());
            let mut added = Vec::new();
            let mut rest = base;
            for id in owned_by_seat {
                if self.catalog.get(id).is_some_and(|d| d.is_dungeon()) {
                    sideboard.push(id.clone());
                } else if let Some(pos) = rest.iter().position(|b| b == id) {
                    rest.swap_remove(pos);
                } else {
                    added.push(id.clone());
                }
            }
            let mut main = self.decks[seat].clone();
            main.extend(added);
            // The cards the effect left in exile are not in the deck (rule 728.5).
            for (id, owner, _) in &restart.exempt {
                if *owner == seat
                    && let Some(pos) = main.iter().position(|c| c == id)
                {
                    main.remove(pos);
                }
            }
            seat_decks.push(SeatDeck {
                main,
                commanders: self.commanders[seat].clone(),
                commander_colors: self.commander_colors[seat].clone(),
                companion: self.companions[seat].clone(),
                sideboard,
                stickers: self.stickers[seat].clone(),
                circled: self.circles[seat].clone(),
            });
        }

        let new_seed = self.rng.next_u64();
        let Ok(mut game) = Game::new(
            self.config.clone(),
            seat_decks,
            new_seed,
            self.catalog.clone(),
        ) else {
            return;
        };
        // The record of the game stays whole, so a replay restarts at the same point.
        game.seed = self.seed;
        game.decks = self.decks.clone();
        game.sideboards = self.sideboards.clone();
        game.decision_log = std::mem::take(&mut self.decision_log);
        game.log_events = std::mem::take(&mut self.log_events);
        game.log_events
            .push(LogEvent::Note("The game is restarted".to_string()));
        game.starting_player = restart.controller;
        game.active_player = restart.controller;
        game.next_group_id = game.next_group_id.max(self.next_group_id);

        // Fewer cards than the opening hand: the draw from an empty library loses (rule 728.3).
        for seat in 0..n {
            let hand = game.players[seat]
                .hand
                .total_count()
                .to_usize()
                .unwrap_or(0);
            if hand < game.config.starting_hand_size {
                game.players[seat].drew_from_empty = true;
            }
        }

        // The cards left in exile start the new game there (rule 728.5). A commander among
        // them stays its deck's commander but does not begin in the command zone
        // (rule 728.5a).
        let mut returning = Vec::new();
        for (id, owner, commander) in &restart.exempt {
            if let Some(slot) = commander {
                let doomed: Vec<GroupId> = game
                    .command
                    .groups
                    .iter()
                    .filter(|g| g.state.commander == Some(*slot))
                    .map(|g| g.id)
                    .collect();
                game.command.groups.retain(|g| !doomed.contains(&g.id));
            }
            let mut state = ObjectState::new_card(id.clone(), PlayerId(*owner));
            state.commander = *commander;
            let gid = game.gen_group_id();
            let gid = game.exile.insert(state, Qty::ONE, true, gid);
            returning.push(gid);
        }
        if restart.then_battlefield {
            game.restart_return = Some((restart.controller, returning));
        }
        game.stage = GameStage::Mulligan;
        *self = game;
    }

    /// The cards a restart left in exile are put onto the battlefield under the control of the
    /// player who restarted the game, just before the first turn's untap step (rule 728.4).
    pub(crate) fn put_restart_cards_onto_battlefield(&mut self) {
        let Some((controller, cards)) = self.restart_return.take() else {
            return;
        };
        for gid in cards {
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                object: gid,
                from: crate::zone::ZoneId::Exile,
                to: crate::zone::ZoneId::Battlefield,
                qty: Qty::ONE,
            });
            if let Some((crate::zone::ZoneId::Battlefield, landed)) = self.lki.moved_to(gid) {
                self.modify_battlefield_state(landed, &Qty::ONE, |s| {
                    s.controller = PlayerId(controller);
                });
            }
        }
        self.bump_characteristics_generation();
    }
}

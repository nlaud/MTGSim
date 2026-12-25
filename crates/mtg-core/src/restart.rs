use crate::game::{Game, GameStage, LogEvent};
use crate::object::{CommanderId, GroupId, ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::replay::SeatDeck;
use crate::resolution::ResolutionContext;
use mtg_ir::effect::Effect;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingRestart {
    pub controller: usize,
    pub exempt: Vec<ExemptCard>,
    pub then_battlefield: bool,
}

/// A card the restart leaves in exile instead of shuffling it into its owner's new deck.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExemptCard {
    pub card_id: String,
    pub owner: usize,
    pub commander: Option<CommanderId>,
}

impl Game {
    pub(crate) fn action_restart_game(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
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
                if self.state_matches_filter(
                    &group.state,
                    filter,
                    Some(context.source_permanent()),
                    controller,
                ) {
                    for _ in 0..group.qty.to_usize().unwrap_or(1) {
                        exempt.push(ExemptCard {
                            card_id: id.clone(),
                            owner: group.state.owner.0,
                            commander: group.state.commander,
                        });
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
            for g in player.library.iter_top_to_bottom() {
                count(&g.state, &g.qty);
            }
            for g in &player.hand.groups {
                count(&g.state, &g.qty);
            }
            for g in player.graveyard.iter_top_to_bottom() {
                count(&g.state, &g.qty);
            }
        }
        for g in &self.battlefield.groups {
            count(&g.state, &g.qty);
        }
        for p in &self.phased_out {
            count(&p.group.state, &p.group.qty);
        }
        for g in &self.exile.groups {
            count(&g.state, &g.qty);
        }
        for g in &self.command.groups {
            count(&g.state, &g.qty);
        }
        for g in self.stack.iter_top_to_bottom() {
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

    pub(crate) fn perform_restart(&mut self) {
        let Some(restart) = self.pending_restart.take() else {
            return;
        };
        let n = self.players.len();
        let owned = self.owned_cards_by_seat();
        let mut seat_decks = Vec::with_capacity(n);
        for (seat, owned_by_seat) in owned.iter().enumerate() {
            let mut base: Vec<String> = self.decks[seat].clone();
            base.extend(self.commanders[seat].iter().cloned());
            base.extend(self.companions[seat].iter().cloned());
            let mut sideboard = self.players[seat].sideboard.clone();
            sideboard.extend(self.players[seat].dungeons_outside.iter().cloned());
            let mut added = Vec::new();
            let mut rest = base;
            for id in owned_by_seat {
                if self.catalog.peek(id).is_some_and(|d| d.is_dungeon()) {
                    continue;
                }
                if let Some(pos) = rest.iter().position(|b| b == id) {
                    rest.swap_remove(pos);
                } else {
                    added.push(id.clone());
                }
            }
            let mut main = self.decks[seat].clone();
            main.extend(added);
            for exempt in &restart.exempt {
                if exempt.owner == seat
                    && let Some(pos) = main.iter().position(|c| *c == exempt.card_id)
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
                attraction_lights: self.attraction_lights[seat].clone(),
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
        self.carry_replay_record_into(&mut game);
        game.starting_player = restart.controller;
        game.active_player = restart.controller;
        game.next_group_id = game.next_group_id.max(self.next_group_id);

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

        let mut returning = Vec::new();
        for ExemptCard {
            card_id,
            owner,
            commander,
        } in &restart.exempt
        {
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
            let mut state = ObjectState::new_card(card_id.clone(), PlayerId(*owner));
            state.commander = *commander;
            let gid = game.gen_group_id();
            let gid = game
                .exile
                .insert(state, Qty::ONE, crate::zone::PilePin::Pinned, gid);
            returning.push(gid);
        }
        if restart.then_battlefield {
            game.restart_return = Some((restart.controller, returning));
        }
        game.stage = GameStage::Mulligan;
        *self = game;
    }

    /// Moves what a replay of the whole match needs into the restarted game: the first seed,
    /// the decks, the decisions and the log.
    fn carry_replay_record_into(&mut self, game: &mut Game) {
        game.seed = self.seed;
        game.decks = self.decks.clone();
        game.sideboards = self.sideboards.clone();
        game.decision_log = std::mem::take(&mut self.decision_log);
        game.log_events = std::mem::take(&mut self.log_events);
        game.log_events
            .push(LogEvent::Note("The game is restarted".to_string()));
    }

    pub(crate) fn put_restart_cards_onto_battlefield(&mut self) {
        let Some((controller, cards)) = self.restart_return.take() else {
            return;
        };
        for gid in cards {
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                under: None,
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

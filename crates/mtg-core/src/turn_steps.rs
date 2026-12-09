//! What each step of the turn does when the game advances to it (rules 500 to 514).

use crate::decision::DecisionError;
use crate::decision::{Decision, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::*;
use crate::keywords::can_attack;
use crate::object::{Group, GroupId, ObjectKind};
use crate::qty::Qty;
use crate::turn::{Phase, Step};
use crate::zone::ZoneId;
use mtg_ir::CardType;

impl Game {
    pub(crate) fn apply_discard(
        &mut self,
        card_ids: Vec<crate::object::GroupId>,
    ) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        match req {
            DecisionRequest::DiscardToHandSize { seat, count, cards } => {
                let seat = *seat;
                let count = *count;
                let cards = cards.clone();
                self.validate_hand_picks(seat, &card_ids, &cards, count)?;

                // Discarding to pay an activation's cost goes on with the activation.
                if let Some((activation, prior_request)) = self.pending_activation.take() {
                    self.activation_discard = Some(card_ids.clone());
                    self.pending_request = Some(prior_request);
                    let result = self.submit(activation);
                    if result.is_err() {
                        self.activation_discard = None;
                        return result;
                    }
                    self.decision_log.push(Decision::Discard { card_ids });
                    return Ok(());
                }
                self.discard_hand_cards(seat, &card_ids)?;
                self.decision_log.push(Decision::Discard { card_ids });
                if self.pending_resolution.is_some() {
                    // The spell or ability that made the player discard goes on.
                    self.pending_request = None;
                    self.continue_resolution();
                    self.release_pins();
                } else {
                    self.has_discarded_in_cleanup = true;
                }
                Ok(())
            }
            _ => Err(DecisionError::InvalidDecision(
                "Discard is only valid when discarding to hand size".to_string(),
            )),
        }
    }
}

impl Game {
    pub(crate) fn step_untap(&mut self) -> Option<DecisionRequest> {
        let active = self.active_player;
        // Rule 703.4b: after the phasing action, the day or night designation may change.
        self.check_day_night_change();
        let matching_ids: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| self.effective_controller(g) == active)
            .map(|g| g.id)
            .collect();
        let doesnt_untap: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| {
                matching_ids.contains(&g.id) && self.compute_characteristics(g).doesnt_untap
            })
            .map(|g| g.id)
            .collect();
        for group in &mut self.battlefield.groups {
            if matching_ids.contains(&group.id) {
                // A stun counter is removed instead of untapping (rule 122.1d).
                let stun = group
                    .state
                    .counters
                    .get(&mtg_ir::obj_ref::CounterKind::Stun)
                    .cloned();
                match stun {
                    Some(n) if n > Qty::ZERO && group.state.tapped => {
                        let next = &n - &Qty::ONE;
                        if next.is_zero() {
                            group
                                .state
                                .counters
                                .remove(&mtg_ir::obj_ref::CounterKind::Stun);
                        } else {
                            group
                                .state
                                .counters
                                .insert(mtg_ir::obj_ref::CounterKind::Stun, next);
                        }
                    }
                    // Rule 502.3: an effect can keep a permanent from untapping.
                    _ if doesnt_untap.contains(&group.id) => {}
                    _ => group.state.tapped = false,
                }
                group.state.summoning_sick = false;
            }
        }
        self.battlefield.merge_equal_unpinned();
        // The upkeep step is skipped when an effect says so (rule 500.11).
        let next = self.next_step_after(Step::Untap).unwrap_or(Step::Upkeep);
        self.step = next;
        self.phase = next.phase();
        self.check_step_triggers(next);
        self.priority_player = next.receives_priority().then_some(self.active_player);
        self.consecutive_passes = 0;
        None
    }

    pub(crate) fn step_upkeep(&mut self) -> Option<DecisionRequest> {
        let seat = self.priority_player.unwrap_or(self.active_player);
        Some(self.priority_request_or_triggers(seat))
    }

    pub(crate) fn step_draw(&mut self) -> Option<DecisionRequest> {
        let player_count = self.players.len();
        let skips_draw = self.turn_number == 1
            && self.active_player == self.starting_player
            && player_count == 2;

        if !skips_draw && !self.has_drawn_this_turn && !self.players[self.active_player].lost {
            self.draw_cards(self.active_player, 1);
            self.has_drawn_this_turn = true;
        }

        if let Some(go) = self.check_state_based_actions() {
            return Some(self.end_game(go));
        }
        if let Some(ref req) = self.pending_request {
            return Some(req.clone());
        }

        let seat = self.priority_player.unwrap_or(self.active_player);
        Some(self.priority_request_or_triggers(seat))
    }

    pub(crate) fn step_main(&mut self) -> Option<DecisionRequest> {
        let seat = self.priority_player.unwrap_or(self.active_player);
        Some(self.priority_request_or_triggers(seat))
    }

    pub(crate) fn step_beginning_of_combat(&mut self) -> Option<DecisionRequest> {
        self.declared_attackers_this_step = false;
        self.declared_blockers_this_step = false;
        self.blockers_declared_by.clear();
        self.combat_defenders_by_attacker.clear();
        self.first_strike_damage_done = false;
        self.regular_damage_done = false;
        self.damage_assignments = None;
        for group in &mut self.battlefield.groups {
            group.state.struck_first = false;
        }
        let seat = self.priority_player.unwrap_or(self.active_player);
        Some(self.priority_request_or_triggers(seat))
    }

    pub(crate) fn step_declare_attackers(&mut self) -> Option<DecisionRequest> {
        let player_count = self.players.len();
        if self.players[self.active_player].lost {
            // Rule 800.4j: No declare attackers step occurs during a combat phase with no active player.
            self.declared_attackers_this_step = true;
            self.step = Step::EndOfCombat;
            self.priority_player = None;
            return None;
        }
        if !self.declared_attackers_this_step {
            let active = self.active_player;
            let mut legal_attackers = Vec::new();
            for g in &self.battlefield.groups {
                let chars = self.compute_characteristics(g);
                if chars.controller == active && !g.state.tapped {
                    if chars
                        .card_types
                        .contains(&mtg_ir::card_type::CardType::Creature)
                        && !chars.cant_attack
                        && can_attack(g.state.summoning_sick, &chars.keywords)
                    {
                        legal_attackers.push(g.id);
                    }
                }
            }

            if legal_attackers.is_empty() {
                // Rule 508.8: If no creatures are declared as attackers, skip the declare blockers
                // and combat damage steps, and proceed to the end of combat step.
                self.declared_attackers_this_step = true;
                self.step = Step::EndOfCombat;
                self.priority_player = None;
                return None;
            }

            let mut defenders: Vec<crate::combat::AttackTarget> = (0..player_count)
                .filter(|&s| s != self.active_player && !self.players[s].lost)
                .map(crate::combat::AttackTarget::Player)
                .collect();

            for g in &self.battlefield.groups {
                let chars = self.compute_characteristics(g);
                if chars.card_types.contains(&CardType::Planeswalker) {
                    let ctrl = self.effective_controller(g);
                    if ctrl != self.active_player && !self.players[ctrl].lost {
                        defenders.push(crate::combat::AttackTarget::Planeswalker(g.id));
                    }
                }
                if chars.card_types.contains(&CardType::Battle) {
                    if let Some(protector) = g.state.protector {
                        if protector != self.active_player && !self.players[protector].lost {
                            defenders.push(crate::combat::AttackTarget::Battle(g.id));
                        }
                    }
                }
            }

            let attack_costs: Vec<(crate::combat::AttackTarget, u32)> = defenders
                .iter()
                .map(|d| (*d, self.attack_tax(*d)))
                .filter(|(_, tax)| *tax > 0)
                .collect();
            legal_attackers.retain(|&gid| {
                self.battlefield.find(gid).is_some_and(|g| {
                    let chars = self.compute_characteristics(g);
                    defenders.iter().any(|&t| match t {
                        crate::combat::AttackTarget::Player(def_seat) => {
                            !chars.cant_attack_players.contains(&def_seat)
                        }
                        _ => true,
                    })
                })
            });

            if legal_attackers.is_empty() {
                self.declared_attackers_this_step = true;
                self.step = Step::EndOfCombat;
                self.priority_player = None;
                return None;
            }

            let req = DecisionRequest::DeclareAttackers {
                seat: self.active_player,
                legal_attackers,
                defenders,
                attack_costs,
            };
            self.pending_request = Some(req.clone());
            return Some(req);
        }

        let seat = self.priority_player.unwrap_or(self.active_player);
        Some(self.priority_request_or_triggers(seat))
    }

    pub(crate) fn step_declare_blockers(&mut self) -> Option<DecisionRequest> {
        if !self.declared_blockers_this_step {
            // Each player being attacked declares blockers in turn, starting after
            // the active player (rules 509.1 and 802.4).
            if let Some(req) = self.next_block_request() {
                self.pending_request = Some(req.clone());
                return Some(req);
            }
            self.declared_blockers_this_step = true;
            self.emit_unblocked_attackers();
            self.priority_player = Some(self.active_player);
            return None;
        }

        let seat = self.priority_player.unwrap_or(self.active_player);
        Some(self.priority_request_or_triggers(seat))
    }

    /// Notes which creatures have first strike or double strike as the first-strike combat
    /// damage step begins: the second step leaves them out unless they have double strike
    /// (rule 510.4).
    fn note_first_strikers(&mut self) {
        let strikers: Vec<bool> = self
            .battlefield
            .groups
            .iter()
            .map(|g| {
                self.with_characteristics(g, |c| {
                    crate::keywords::has_first_strike_damage(&c.keywords)
                })
            })
            .collect();
        for (group, struck) in self.battlefield.groups.iter_mut().zip(strikers) {
            group.state.struck_first = struck;
        }
    }

    pub(crate) fn step_first_strike_combat_damage(&mut self) -> Option<DecisionRequest> {
        if !self.first_strike_damage_done {
            self.note_first_strikers();
            if let Some(req) = self.damage_assignment_request(true) {
                self.pending_request = Some(req.clone());
                return Some(req);
            }
            self.perform_combat_damage(true);
            self.first_strike_damage_done = true;
            if let Some(go) = self.check_state_based_actions() {
                return Some(self.end_game(go));
            }
            if let Some(ref req) = self.pending_request {
                return Some(req.clone());
            }
        }
        let seat = self.priority_player.unwrap_or(self.active_player);
        Some(self.priority_request_or_triggers(seat))
    }

    pub(crate) fn step_combat_damage(&mut self) -> Option<DecisionRequest> {
        if !self.regular_damage_done {
            if let Some(req) = self.damage_assignment_request(false) {
                self.pending_request = Some(req.clone());
                return Some(req);
            }
            self.perform_combat_damage(false);
            self.regular_damage_done = true;
            if let Some(go) = self.check_state_based_actions() {
                return Some(self.end_game(go));
            }
            if let Some(ref req) = self.pending_request {
                return Some(req.clone());
            }
        }
        let seat = self.priority_player.unwrap_or(self.active_player);
        Some(self.priority_request_or_triggers(seat))
    }

    pub(crate) fn step_end_of_combat_or_end_step(&mut self) -> Option<DecisionRequest> {
        let seat = self.priority_player.unwrap_or(self.active_player);
        Some(self.priority_request_or_triggers(seat))
    }

    pub(crate) fn step_cleanup(&mut self) -> Option<DecisionRequest> {
        // Rule 514.3a: players hold priority in this cleanup step only when something happened
        // in it, and another cleanup step begins once they all pass with an empty stack.
        if self.cleanup_priority
            && let Some(seat) = self.priority_player
        {
            return Some(self.priority_request_or_triggers(seat));
        }
        self.cleanup_priority = false;
        let hand_count = if self.players[self.active_player].lost {
            0
        } else {
            self.players[self.active_player]
                .hand
                .total_count()
                .to_usize()
                .unwrap_or(0)
        };
        // Rule 402.2: the maximum hand size comes from the game configuration.
        let max_hand = self.config.max_hand_size;
        if hand_count > max_hand && !self.has_discarded_in_cleanup {
            let excess = hand_count - max_hand;
            let cards = self.players[self.active_player]
                .hand
                .groups
                .iter()
                .map(|g| g.id)
                .collect();
            let req = DecisionRequest::DiscardToHandSize {
                seat: self.active_player,
                count: excess,
                cards,
            };
            self.pending_request = Some(req.clone());
            return Some(req);
        }

        // Rule 514.2: Damage wears off and until end of turn effects end
        let expired_control_effects: std::collections::HashSet<crate::continuous::EffectId> = self
            .continuous_effects
            .iter()
            .filter(|e| {
                e.duration == mtg_ir::continuous::EffectDuration::UntilEndOfTurn
                    && matches!(
                        e.modification,
                        mtg_ir::continuous::ContinuousModification::ChangeController(_)
                    )
            })
            .map(|e| e.id)
            .collect();
        let expired_ids: std::collections::HashSet<crate::continuous::EffectId> = self
            .continuous_effects
            .iter()
            .filter(|e| e.duration == mtg_ir::continuous::EffectDuration::UntilEndOfTurn)
            .map(|e| e.id)
            .collect();
        self.continuous_effects
            .retain(|e| e.duration != mtg_ir::continuous::EffectDuration::UntilEndOfTurn);
        self.replacement_effects
            .retain(|e| e.duration != mtg_ir::continuous::EffectDuration::UntilEndOfTurn);
        if !expired_ids.is_empty() {
            self.bump_characteristics_generation();
        }

        // Rule 800.4c: when a control effect ends and the default controller left, the object is exiled.
        let exiled_ids: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| self.players[self.effective_controller(g)].lost)
            .map(|g| g.id)
            .collect();
        for gid in exiled_ids {
            if let Some(pos) = self.battlefield.groups.iter().position(|g| g.id == gid) {
                let g = self.battlefield.groups.remove(pos);
                let mut state = g.state;
                state.become_new_object();
                self.exile.insert(state, g.qty, false, gid);
            }
        }

        for g in &mut self.battlefield.groups {
            g.state.marked_damage = 0;
            g.state.deathtouch_damage = false;
            if g.state
                .applied_effects
                .iter()
                .any(|id| expired_control_effects.contains(id))
            {
                g.state.summoning_sick = true;
            }
            g.state
                .applied_effects
                .retain(|id| !expired_ids.contains(id));
            g.state.attacking = None;
            g.state.last_defender = None;
            g.state.had_to_attack = false;
            g.state.blocking = None;
            g.state.triggers_this_turn.clear();
        }
        self.next_spell_effects.clear();
        self.ignored_statics.clear();
        self.delayed_triggers.retain(|dt| !dt.until_end_of_turn);
        self.granted_triggers.retain(|gt| !gt.until_end_of_turn);
        self.battlefield.merge_equal_unpinned();
        self.attacks.clear();
        self.combat_defenders_by_attacker.clear();
        self.blocks.clear();
        self.blocked_attackers.clear();

        // Rule 514.3a: state-based actions are checked and triggered abilities are put on the
        // stack. If any happened, the active player gets priority and another cleanup step
        // begins afterwards.
        let carried_events = self.game_events.len();
        if let Some(go) = self.check_state_based_actions() {
            return Some(self.end_game(go));
        }
        if let Some(req) = self.pending_request.clone() {
            return Some(req);
        }
        let performed = self.game_events.len() > carried_events;
        self.collect_triggers();
        if performed || !self.pending_triggers.is_empty() {
            self.has_discarded_in_cleanup = false;
            self.cleanup_priority = true;
            let seat = self.first_priority_player();
            self.priority_player = Some(seat);
            return Some(self.priority_request_or_triggers(seat));
        }
        // The spells the turn's active player cast decide the next day or night check
        // (rule 732.2).
        self.last_turn_spells = self.players[self.active_player].spells_cast_this_turn;

        // Empty all mana pools and reset per-turn counters
        for p in &mut self.players {
            p.mana_pool.empty();
            p.spells_cast_this_turn = 0;
            p.cards_drawn_this_turn = 0;
            p.tally = crate::player_stats::TurnTally::default();
            p.revealed_draw_cards.clear();
        }

        // Turn transition
        let old_active = self.active_player;
        let new_active = self.seat_of_next_turn(old_active);
        self.active_player = new_active;

        // Rule 800.4m: Expire UntilYourNextTurn effects for skipped players who left, and for the new active player
        let mut expired_seats = Vec::new();
        let player_count = self.players.len();
        let mut curr = (old_active + 1) % player_count;
        while curr != new_active {
            if self.players[curr].lost {
                expired_seats.push(curr);
            }
            curr = (curr + 1) % player_count;
        }
        expired_seats.push(new_active);

        let expired_turn_ids: std::collections::HashSet<crate::continuous::EffectId> = self
            .continuous_effects
            .iter()
            .filter(|e| {
                e.duration == mtg_ir::continuous::EffectDuration::UntilYourNextTurn
                    && expired_seats.contains(&e.controller)
            })
            .map(|e| e.id)
            .collect();
        self.continuous_effects.retain(|e| {
            !(e.duration == mtg_ir::continuous::EffectDuration::UntilYourNextTurn
                && expired_seats.contains(&e.controller))
        });
        self.replacement_effects.retain(|e| {
            !(e.duration == mtg_ir::continuous::EffectDuration::UntilYourNextTurn
                && expired_seats.contains(&e.controller))
        });
        if !expired_turn_ids.is_empty() {
            self.bump_characteristics_generation();
        }
        // Every turn has its own number (rule 500.1), not every round.
        self.turn_number += 1;
        self.begin_player_control();
        self.step = Step::Untap;
        self.phase = Phase::Beginning;
        self.lands_played_this_turn = 0;
        self.attacked_this_turn.clear();
        self.combat_progress = Default::default();
        self.lands_arrived_this_turn.clear();
        self.has_drawn_this_turn = false;
        self.has_discarded_in_cleanup = false;
        self.consecutive_passes = 0;
        self.priority_player = None;
        for g in &mut self.battlefield.groups {
            g.state.activations_this_turn.clear();
            g.state.loyalty_activated_this_turn = false;
            g.state.triggers_this_turn.clear();
        }
        self.log_events.push(LogEvent::TurnStart {
            turn_number: self.turn_number,
            active_player: self.active_player,
        });
        None
    }
}

impl Game {
    /// Moves the chosen cards from a hand to the graveyard as a discard (rule 701.9).
    pub(crate) fn discard_hand_cards(
        &mut self,
        seat: usize,
        card_ids: &[crate::object::GroupId],
    ) -> Result<(), DecisionError> {
        let mut card_identifiers = Vec::new();
        for &gid in card_ids {
            let g = self.players[seat]
                .hand
                .find(gid)
                .ok_or(DecisionError::ObjectNotFound(gid.0))?;
            let cid = match &g.state.kind {
                ObjectKind::Card(id) => id.clone(),
                ObjectKind::Token(t) => t.name.clone(),
                ObjectKind::Ability(ab) => ab
                    .source_card_id
                    .clone()
                    .unwrap_or_else(|| "Ability".to_string()),
            };
            card_identifiers.push(cid);
        }

        for &gid in card_ids {
            let new_split_id = self.gen_group_id();
            let split_group = self.players[seat]
                .hand
                .split_off(gid, &Qty::ONE, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(gid.0))?;

            self.lki
                .record(gid, split_group.state.clone(), ZoneId::Hand(seat));
            let new_gid = self.gen_group_id();
            self.players[seat]
                .graveyard
                .push_top(Group::new(new_gid, Qty::ONE, split_group.state));
        }

        for &gid in card_ids {
            self.game_events.push(GameEvent {
                kind: GameEventKind::Discard {
                    player: seat,
                    card: Some(gid),
                },
                qty: Qty::ONE,
            });
        }
        self.log_events.push(LogEvent::Discard {
            seat,
            card_ids: card_identifiers,
        });
        Ok(())
    }
}

//! Opening hands and mulligans (rule 103.5).

use crate::decision::DecisionError;
use crate::decision::{Decision, DecisionRequest};
use crate::game::*;
use crate::object::ObjectKind;
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use crate::replay::FreeMulligan;
use crate::turn::{Phase, Step};
use crate::zone::ZoneId;
use mtg_ir::{Ability, OpeningHandAbility};

impl Game {
    fn opening_hand_ability_of(&self, state: &ObjectState) -> Option<OpeningHandAbility> {
        let ObjectKind::Card(card_id) = &state.kind else {
            return None;
        };
        let def = self.catalog.get(card_id)?;
        def.face.abilities.iter().find_map(|ab| match ab {
            Ability::OpeningHand(oh) => Some(oh.clone()),
            _ => None,
        })
    }

    pub(crate) fn opening_hand_exile_and_draw_cards(&self, seat: usize) -> Vec<GroupId> {
        self.players[seat]
            .hand
            .groups
            .iter()
            .filter(|g| {
                matches!(
                    self.opening_hand_ability_of(&g.state),
                    Some(OpeningHandAbility::MulliganExileAndDraw)
                )
            })
            .map(|g| g.id)
            .collect()
    }

    pub(crate) fn opening_hand_action_cards(&self, seat: usize) -> Vec<GroupId> {
        self.players[seat]
            .hand
            .groups
            .iter()
            .filter(|g| {
                !self.players[seat].revealed_opening_cards.contains(&g.id)
                    && matches!(
                        self.opening_hand_ability_of(&g.state),
                        Some(
                            OpeningHandAbility::BeginOnBattlefield
                                | OpeningHandAbility::Reveal { .. }
                        )
                    )
            })
            .map(|g| g.id)
            .collect()
    }
    pub(crate) fn redraw_opening_hand(&mut self, seat: usize) {
        let hand_groups = std::mem::take(&mut self.players[seat].hand.groups);
        let library_runs = std::mem::take(&mut self.players[seat].library.runs);
        let mut counted: Vec<(ObjectState, Qty)> = Vec::new();
        let all = hand_groups
            .into_iter()
            .map(|g| (g.state, g.qty))
            .chain(library_runs.into_iter().map(|g| (g.state, g.qty)));
        for (state, qty) in all {
            if let Some(entry) = counted.iter_mut().find(|(s, _)| *s == state) {
                entry.1 += &qty;
            } else {
                counted.push((state, qty));
            }
        }

        for (state, qty) in self.rng.shuffle_multiset(counted) {
            let gid = self.gen_group_id();
            self.players[seat]
                .library
                .push_bottom(Group::new(gid, qty, state));
        }

        self.draw_cards(seat, self.config.starting_hand_size);
    }

    fn effective_mulligans(&self, seat: usize) -> usize {
        let taken = self.players[seat].mulligan_count as usize;
        let is_first_free = match self.config.free_mulligan {
            FreeMulligan::Never => false,
            FreeMulligan::Multiplayer => self.players.len() > 2,
            FreeMulligan::Always => true,
        };
        if is_first_free {
            taken.saturating_sub(1)
        } else {
            taken
        }
    }

    pub(crate) fn mulligans_owed(&self, seat: usize) -> usize {
        let owed = self.effective_mulligans(seat);
        let hand = self.players[seat]
            .hand
            .total_count()
            .to_usize()
            .unwrap_or(0);
        owed.min(hand)
    }

    pub(crate) fn validate_hand_picks(
        &self,
        seat: usize,
        ids: &[GroupId],
        allowed: &[GroupId],
        expected: usize,
    ) -> Result<(), DecisionError> {
        if ids.len() != expected {
            return Err(DecisionError::InvalidDecision(format!(
                "Expected {expected} cards, got {}",
                ids.len()
            )));
        }
        let mut wanted: std::collections::BTreeMap<GroupId, usize> =
            std::collections::BTreeMap::new();
        for id in ids {
            if !allowed.contains(id) {
                return Err(DecisionError::ObjectNotFound(id.0));
            }
            *wanted.entry(*id).or_insert(0) += 1;
        }
        for (id, n) in wanted {
            let group = self.players[seat]
                .hand
                .find(id)
                .ok_or(DecisionError::ObjectNotFound(id.0))?;
            if group.qty < Qty::from(n) {
                return Err(DecisionError::InsufficientQuantity);
            }
        }
        Ok(())
    }
}

impl Game {
    pub(crate) fn apply_keep(&mut self) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        match req {
            DecisionRequest::Mulligan { seat, .. } => {
                let seat = *seat;
                self.players[seat].declared_keep = true;
                self.decision_log.push(Decision::Keep);
                self.log_events.push(LogEvent::Keep { seat });
                Ok(())
            }
            _ => Err(DecisionError::InvalidDecision(
                "Keep is only valid during mulligan declaration".to_string(),
            )),
        }
    }

    pub(crate) fn apply_mulligan(&mut self) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        match req {
            DecisionRequest::Mulligan { seat, .. } => {
                let seat = *seat;
                if self.effective_mulligans(seat) >= self.config.starting_hand_size {
                    return Err(DecisionError::InvalidDecision(
                        "No cards left to mulligan".to_string(),
                    ));
                }
                self.players[seat].mulligan_count += 1;
                self.players[seat].mulligan_pending = true;

                self.decision_log.push(Decision::Mulligan);
                self.log_events.push(LogEvent::Mulligan {
                    seat,
                    count: self.players[seat].mulligan_count,
                });
                Ok(())
            }
            _ => Err(DecisionError::InvalidDecision(
                "Mulligan is only valid during mulligan declaration".to_string(),
            )),
        }
    }

    pub(crate) fn apply_london_mulligan_bottom(
        &mut self,
        card_ids: Vec<crate::object::GroupId>,
    ) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        match req {
            DecisionRequest::LondonMulliganBottom { seat, count, cards } => {
                let seat = *seat;
                let count = *count;
                let cards = cards.clone();
                self.validate_hand_picks(seat, &card_ids, &cards, count)?;

                let mut card_identifiers = Vec::new();
                for &gid in &card_ids {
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

                for &gid in &card_ids {
                    let new_split_id = self.gen_group_id();
                    let split_group = self.players[seat]
                        .hand
                        .split_off(gid, &Qty::ONE, new_split_id)
                        .ok_or(DecisionError::ObjectNotFound(gid.0))?;

                    self.lki
                        .record(gid, split_group.state.clone(), ZoneId::Hand(seat));
                    let new_gid = self.gen_group_id();
                    self.players[seat].library.push_bottom(Group::new(
                        new_gid,
                        Qty::ONE,
                        split_group.state,
                    ));
                }

                self.players[seat].bottom_done = true;
                self.decision_log
                    .push(Decision::LondonMulliganBottom { card_ids });
                self.log_events.push(LogEvent::BottomCards {
                    seat,
                    count,
                    card_ids: card_identifiers,
                });
                Ok(())
            }
            _ => Err(DecisionError::InvalidDecision(
                "LondonMulliganBottom is only valid during mulligan bottoming".to_string(),
            )),
        }
    }

    /// Exiles the opening hand and draws that many cards any time a mulligan could be taken
    /// (rule 103.5b). Does not count as taking a mulligan; the seat still decides Keep/Mulligan.
    pub(crate) fn apply_mulligan_exile_and_draw(
        &mut self,
        card_id: GroupId,
    ) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let DecisionRequest::Mulligan { seat, .. } = req else {
            return Err(DecisionError::InvalidDecision(
                "MulliganExileAndDraw is only valid during mulligan declaration".to_string(),
            ));
        };
        let seat = *seat;
        let allowed = self.opening_hand_exile_and_draw_cards(seat);
        if !allowed.contains(&card_id) {
            return Err(DecisionError::ObjectNotFound(card_id.0));
        }

        let count = self.players[seat]
            .hand
            .total_count()
            .to_usize()
            .unwrap_or(0);
        let hand_groups = std::mem::take(&mut self.players[seat].hand.groups);
        for g in hand_groups {
            self.lki.record(g.id, g.state.clone(), ZoneId::Hand(seat));
            let new_gid = self.gen_group_id();
            self.exile.insert(g.state, g.qty, false, new_gid);
        }

        self.draw_cards(seat, count);
        self.decision_log
            .push(Decision::MulliganExileAndDraw { card_id });
        self.log_events.push(LogEvent::Note(format!(
            "Seat {} exiles their opening hand and draws {count} card{}",
            seat + 1,
            if count == 1 { "" } else { "s" }
        )));
        Ok(())
    }

    /// Performs an opening-hand action after mulligans complete, or finishes them when `None`
    /// (rules 103.6, 103.6a, 103.6b).
    pub(crate) fn apply_opening_hand_action(
        &mut self,
        card_id: Option<GroupId>,
    ) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let DecisionRequest::OpeningHandActions { seat, .. } = req else {
            return Err(DecisionError::InvalidDecision(
                "OpeningHandAction is only valid during opening-hand actions".to_string(),
            ));
        };
        let seat = *seat;

        let Some(gid) = card_id else {
            self.players[seat].opening_hand_done = true;
            self.decision_log
                .push(Decision::OpeningHandAction { card_id: None });
            return Ok(());
        };

        if !self.opening_hand_action_cards(seat).contains(&gid) {
            return Err(DecisionError::ObjectNotFound(gid.0));
        }
        let group = self.players[seat]
            .hand
            .find(gid)
            .ok_or(DecisionError::ObjectNotFound(gid.0))?
            .clone();
        let Some(oh) = self.opening_hand_ability_of(&group.state) else {
            return Err(DecisionError::InvalidDecision(
                "Card has no opening-hand action".to_string(),
            ));
        };
        let name = self.object_name(&group.state);

        match oh {
            OpeningHandAbility::BeginOnBattlefield => {
                let new_split_id = self.gen_group_id();
                let mut split = self.players[seat]
                    .hand
                    .split_off(gid, &Qty::ONE, new_split_id)
                    .ok_or(DecisionError::ObjectNotFound(gid.0))?;
                self.lki
                    .record(gid, split.state.clone(), ZoneId::Hand(seat));
                split.state.summoning_sick = true;
                split.state.timestamp = crate::object::Stamp(self.gen_timestamp());
                let bf_gid = self.gen_group_id();
                self.battlefield
                    .insert(split.state, Qty::ONE, false, bf_gid);
                self.bump_characteristics_generation();
                self.log_events.push(LogEvent::Note(format!(
                    "Seat {} begins the game with {name} on the battlefield",
                    seat + 1
                )));
            }
            OpeningHandAbility::Reveal { effects } => {
                let revealed_gid = if group.qty > Qty::ONE {
                    let new_split_id = self.gen_group_id();
                    let split = self.players[seat]
                        .hand
                        .split_off(gid, &Qty::ONE, new_split_id)
                        .ok_or(DecisionError::ObjectNotFound(gid.0))?;
                    let pin_gid = self.gen_group_id();
                    self.players[seat]
                        .hand
                        .insert(split.state, Qty::ONE, true, pin_gid);
                    pin_gid
                } else {
                    gid
                };
                self.players[seat].revealed_opening_cards.push(revealed_gid);
                if !effects.is_empty() {
                    let id = self.next_effect_id;
                    self.next_effect_id += 1;
                    self.delayed_triggers.push(crate::triggers::DelayedTrigger {
                        id,
                        source: revealed_gid,
                        controller: seat,
                        ability: mtg_ir::TriggeredAbility {
                            trigger: mtg_ir::trigger::Trigger::Phase {
                                step: mtg_ir::trigger::StepPattern::BeginningOfUpkeep,
                                whose: mtg_ir::trigger::PlayerFilter::Any,
                            },
                            effects,
                            optional: false,
                            intervening_if: None,
                            limit: None,
                        },
                        one_shot: true,
                        until_end_of_turn: false,
                        object: None,
                        x_value: None,
                        granter: None,
                    });
                }
                self.log_events.push(LogEvent::Note(format!(
                    "Seat {} reveals {name} from their opening hand",
                    seat + 1
                )));
            }
            OpeningHandAbility::MulliganExileAndDraw => {
                return Err(DecisionError::InvalidDecision(
                    "MulliganExileAndDraw is not an opening-hand action after mulligans"
                        .to_string(),
                ));
            }
        }

        self.decision_log
            .push(Decision::OpeningHandAction { card_id: Some(gid) });
        Ok(())
    }
}

impl Game {
    pub(crate) fn advance_mulligan(&mut self) -> Option<DecisionRequest> {
        let player_count = self.players.len();
        loop {
            for i in 0..player_count {
                let seat = (self.starting_player + i) % player_count;
                let player = &self.players[seat];
                if !player.lost && !player.declared_keep && !player.mulligan_pending {
                    let exile_cards = self.opening_hand_exile_and_draw_cards(seat);
                    let req = DecisionRequest::Mulligan {
                        seat,
                        mulligan_count: player.mulligan_count,
                        exile_and_draw_cards: (!exile_cards.is_empty()).then_some(exile_cards),
                    };
                    self.pending_request = Some(req.clone());
                    return Some(req);
                }
            }

            let redraw: Vec<usize> = (0..player_count)
                .map(|i| (self.starting_player + i) % player_count)
                .filter(|&seat| self.players[seat].mulligan_pending)
                .collect();
            if redraw.is_empty() {
                break;
            }
            for seat in redraw {
                self.redraw_opening_hand(seat);
                self.players[seat].mulligan_pending = false;
            }
        }

        for i in 0..player_count {
            let seat = (self.starting_player + i) % player_count;
            let owed = self.mulligans_owed(seat);

            if !self.players[seat].lost && owed > 0 && !self.players[seat].bottom_done {
                let cards = self.players[seat]
                    .hand
                    .groups
                    .iter()
                    .map(|g| g.id)
                    .collect();
                let req = DecisionRequest::LondonMulliganBottom {
                    seat,
                    count: owed,
                    cards,
                };
                self.pending_request = Some(req.clone());
                return Some(req);
            }
        }

        // Opening-hand actions after mulligans complete, starting with the starting player
        // (rules 101.4e, 103.6).
        for i in 0..player_count {
            let seat = (self.starting_player + i) % player_count;
            if !self.players[seat].lost && !self.players[seat].opening_hand_done {
                let cards = self.opening_hand_action_cards(seat);
                if cards.is_empty() {
                    self.players[seat].opening_hand_done = true;
                } else {
                    let req = DecisionRequest::OpeningHandActions { seat, cards };
                    self.pending_request = Some(req.clone());
                    return Some(req);
                }
            }
        }

        // Revealed opening-hand cards remain revealed only until the first turn begins (103.6b).
        for p in &mut self.players {
            p.revealed_opening_cards.clear();
        }
        self.stage = GameStage::Play;
        // Just before the first untap step, a restart puts its cards onto the battlefield
        // (rule 728.4).
        self.put_restart_cards_onto_battlefield();
        self.turn_number = 1;
        self.active_player = self.starting_player;
        self.step = Step::Untap;
        self.phase = Phase::Beginning;
        self.lands_played_this_turn = 0;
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
            turn_number: 1,
            active_player: self.starting_player,
        });
        None
    }
}

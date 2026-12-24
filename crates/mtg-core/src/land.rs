use crate::decision::DecisionError;
use crate::decision::{Decision, DecisionRequest, PriorityAction};
use crate::events::{GameEvent, GameEventKind};
use crate::game::*;
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::zone::ZoneId;

impl Game {
    pub(crate) fn land_plays_allowed(&self, seat: usize) -> usize {
        1 + self
            .battlefield
            .groups
            .iter()
            .filter(|g| self.effective_controller(g) == seat)
            .map(|g| {
                let each = self.compute_characteristics(g).extra_land_plays as usize;
                each.saturating_mul(g.copies() as usize)
            })
            .fold(0, usize::saturating_add)
    }

    pub(crate) fn has_library_top_ability(
        &self,
        seat: usize,
        wanted: &mtg_ir::continuous::ContinuousModification,
    ) -> bool {
        self.library_top_ability_source(seat, wanted).is_some()
    }

    pub(crate) fn library_top_ability_source(
        &self,
        seat: usize,
        wanted: &mtg_ir::continuous::ContinuousModification,
    ) -> Option<GroupId> {
        use mtg_ir::ability::Ability;
        let mut hit = None;
        self.battlefield.groups.iter().any(|g| {
            self.effective_controller(g) == seat
                && self
                    .abilities_in_play(g)
                    .iter()
                    .enumerate()
                    .any(|(ab_idx, ab)| {
                        let matched =
                            matches!(ab, Ability::Static(sa) if sa.modifications.contains(wanted));
                        if matched {
                            hit = Some((g.id, ab_idx));
                        }
                        matched
                    })
        });
        let (gid, ab_idx) = hit?;
        self.record_static_rule_hit_by_group(gid, ab_idx);
        Some(gid)
    }

    /// The top card of the library of a seat when it is revealed to everyone (rule 401.5).
    /// While a spell is being cast the new top card is not revealed until it is cast.
    pub(crate) fn revealed_library_top(&self, seat: usize) -> Option<&crate::object::Group> {
        if self.pending_cast.is_some()
            || !self.has_library_top_ability(
                seat,
                &mtg_ir::continuous::ContinuousModification::RevealTopOfLibrary,
            )
        {
            return None;
        }
        self.players[seat].library.top()
    }

    pub(crate) fn library_top_seen_by(
        &self,
        seat: usize,
        viewer: usize,
    ) -> Option<&crate::object::Group> {
        self.revealed_library_top(seat).or_else(|| {
            let may_look = viewer == self.deciding_seat(seat) || viewer == seat;
            (may_look
                && self.pending_cast.is_none()
                && self.has_library_top_ability(
                    seat,
                    &mtg_ir::continuous::ContinuousModification::LookAtTopOfLibrary,
                ))
            .then(|| self.players[seat].library.top())
            .flatten()
        })
    }

    pub(crate) fn castable_cards_seen_by(&self, seat: usize, viewer: usize) -> Vec<GroupId> {
        let mut cards = self.castable_outside_hand_ids(seat);
        if self.library_top_seen_by(seat, viewer).is_none()
            && let Some(top) = self.players[seat].library.top()
        {
            cards.retain(|card| *card != top.id);
        }
        cards
    }

    /// A top card that stops being revealed, even for a moment, is a new object when it is
    /// revealed again (rule 401.6): give it a new identity as the reveal stops.
    pub(crate) fn settle_library_top_identity(&mut self) {
        let wanted = mtg_ir::continuous::ContinuousModification::RevealTopOfLibrary;
        let count = self.players.len();
        self.top_was_revealed.resize(count, false);
        for seat in 0..count {
            let now = self.has_library_top_ability(seat, &wanted);
            if self.top_was_revealed[seat] && !now {
                let fresh = self.gen_group_id();
                if let Some(top) = self.players[seat].library.top_mut() {
                    top.id = fresh;
                }
            }
            self.top_was_revealed[seat] = now;
        }
    }

    pub(crate) fn execute_play_land(
        &mut self,
        seat: usize,
        group_id: GroupId,
        face_index: usize,
    ) -> Result<(), DecisionError> {
        let new_split_id = self.gen_group_id();
        let from_graveyard = self.players[seat].graveyard.find(group_id).is_some();
        let from_exile = self.exile.find(group_id).is_some();
        let split_group = if from_graveyard {
            self.players[seat]
                .graveyard
                .split_off(group_id, &Qty::ONE, new_split_id)
        } else if from_exile {
            self.exile.split_off(group_id, &Qty::ONE, new_split_id)
        } else {
            self.players[seat]
                .hand
                .split_off(group_id, &Qty::ONE, new_split_id)
        }
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        let from_zone = if from_graveyard {
            ZoneId::Graveyard(seat)
        } else if from_exile {
            ZoneId::Exile
        } else {
            ZoneId::Hand(seat)
        };

        let card_id = match &split_group.state.kind {
            ObjectKind::Card(id) => id.clone(),
            ObjectKind::Token(t) => t.name.clone(),
            ObjectKind::Ability(ab) => ab
                .source_card_id
                .clone()
                .unwrap_or_else(|| "Ability".to_string()),
        };

        self.lki
            .record(group_id, split_group.state.clone(), from_zone);

        let mut battlefield_state = split_group.state;
        if from_exile {
            battlefield_state.become_new_object();
            battlefield_state.controller = crate::object::PlayerId(seat);
        }
        battlefield_state.may_cast_by = None;
        battlefield_state.may_play = None;
        battlefield_state.current_face = face_index;

        let enters_as_creature = self
            .catalog
            .peek(&card_id)
            .is_some_and(|d| d.active_face(&battlefield_state).is_creature());
        battlefield_state.summoning_sick = enters_as_creature;
        if !enters_as_creature {
            self.note_land_arrival(&card_id, seat);
        }

        let new_gid = self.gen_group_id();
        let actual_gid =
            self.battlefield
                .insert(battlefield_state, Qty::ONE, crate::PilePin::Pinned, new_gid);
        self.bump_characteristics_generation();
        self.apply_enters_battlefield_replacements(actual_gid, seat);

        self.game_events.push(GameEvent {
            kind: GameEventKind::ZoneChange {
                object: actual_gid,
                from: from_zone,
                to: ZoneId::Battlefield,
            },
            qty: Qty::ONE,
        });
        self.game_events.push(GameEvent {
            kind: GameEventKind::LandPlayed {
                player: seat,
                land: actual_gid,
            },
            qty: Qty::ONE,
        });

        self.lands_played_this_turn += 1;
        self.consecutive_passes = 0;
        self.priority_player = Some(self.active_player);
        self.log_events.push(LogEvent::PlayLand { seat, card_id });
        Ok(())
    }

    pub(crate) fn note_land_arrival(&mut self, card_id: &str, seat: usize) {
        if let Some(arrived) = self
            .lands_arrived_this_turn
            .iter_mut()
            .find(|a| a.card_id == card_id && a.seat == seat)
        {
            arrived.not_yet_creatures += &Qty::ONE;
        } else {
            self.lands_arrived_this_turn
                .push(crate::game::ArrivedLands {
                    card_id: card_id.to_string(),
                    seat,
                    not_yet_creatures: Qty::ONE,
                });
        }
    }
}

impl Game {
    pub(crate) fn apply_play_land(
        &mut self,
        group_id: crate::object::GroupId,
    ) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        match req {
            DecisionRequest::Priority { seat, actions, .. } => {
                if !actions.contains(&PriorityAction::PlayLand { group_id }) {
                    return Err(DecisionError::InvalidDecision(
                        "Cannot play land right now or illegal land choice".to_string(),
                    ));
                }
                let seat = *seat;
                let face_index = self.players[seat]
                    .hand
                    .find(group_id)
                    .or_else(|| self.exile.find(group_id))
                    .or_else(|| self.players[seat].graveyard.find(group_id))
                    .and_then(|g| match &g.state.kind {
                        ObjectKind::Card(id) => self.catalog.peek(id),
                        _ => None,
                    })
                    .and_then(|def| {
                        if def.layout == mtg_ir::CardLayout::ModalDfc {
                            def.faces.iter().position(|f| f.is_land())
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                self.execute_play_land(seat, group_id, face_index)?;
                self.decision_log.push(Decision::PlayLand { group_id });
                Ok(())
            }
            _ => Err(DecisionError::InvalidDecision(
                "PlayLand is only valid when priority permits land play".to_string(),
            )),
        }
    }
}

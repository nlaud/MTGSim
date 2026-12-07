//! Playing lands (rule 305).

use crate::decision::DecisionError;
use crate::decision::{Decision, DecisionRequest, PriorityAction};
use crate::events::{GameEvent, GameEventKind};
use crate::game::*;
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::zone::ZoneId;

impl Game {
    /// How many lands `seat` may play this turn: one, and one more for each effect that allows
    /// an additional land (rules 305.2 and 305.2a).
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

    /// Whether an effect lets `seat` cast or play the cards of `card_type` from their
    /// graveyard (rules 400.7g and 400.7i).
    pub(crate) fn may_use_from_graveyard(
        &self,
        seat: usize,
        def: &crate::catalog::CardDef,
    ) -> bool {
        use mtg_ir::ability::Ability;
        use mtg_ir::continuous::ContinuousModification;
        self.battlefield.groups.iter().any(|g| {
            self.effective_controller(g) == seat
                && self.abilities_in_play(g).iter().any(|ab| {
                    matches!(ab, Ability::Static(sa) if sa.modifications.iter().any(|m| matches!(
                        m,
                        ContinuousModification::MayCastFromGraveyard(t)
                            if def.face.card_types.contains(t)
                    )))
                })
        })
    }

    /// Whether `seat` has a static ability with this modification (rule 401.5).
    pub(crate) fn has_library_top_ability(
        &self,
        seat: usize,
        wanted: &mtg_ir::continuous::ContinuousModification,
    ) -> bool {
        use mtg_ir::ability::Ability;
        self.battlefield.groups.iter().any(|g| {
            self.effective_controller(g) == seat
                && self.abilities_in_play(g).iter().any(
                    |ab| matches!(ab, Ability::Static(sa) if sa.modifications.contains(wanted)),
                )
        })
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
        self.players[seat].library.runs.first()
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
                if let Some(top) = self.players[seat].library.runs.first_mut() {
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
        let split_group = if from_graveyard {
            self.players[seat]
                .graveyard
                .split_off(group_id, &Qty::ONE, new_split_id)
        } else {
            self.players[seat]
                .hand
                .split_off(group_id, &Qty::ONE, new_split_id)
        }
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        let from_zone = if from_graveyard {
            ZoneId::Graveyard(seat)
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
        battlefield_state.current_face = face_index;

        // A land that is also a creature, such as a land creature, has summoning sickness like
        // any creature (rule 302.6). Any other land keeps its pile, and is noted as new this
        // turn: if an effect makes it a creature, it splits off summoning sick.
        let enters_as_creature = self
            .catalog
            .get(&card_id)
            .is_some_and(|d| d.active_face(&battlefield_state).is_creature());
        battlefield_state.summoning_sick = enters_as_creature;
        if !enters_as_creature {
            self.note_land_arrival(&card_id, seat);
        }

        let new_gid = self.gen_group_id();
        let actual_gid = self
            .battlefield
            .insert(battlefield_state, Qty::ONE, false, new_gid);
        self.bump_characteristics_generation();
        self.apply_enters_battlefield_replacements(actual_gid, seat);

        self.game_events.push(GameEvent {
            kind: GameEventKind::ZoneChange {
                object: new_gid,
                from: from_zone,
                to: ZoneId::Battlefield,
            },
            qty: Qty::ONE,
        });
        self.game_events.push(GameEvent {
            kind: GameEventKind::LandPlayed {
                player: seat,
                land: new_gid,
            },
            qty: Qty::ONE,
        });

        self.lands_played_this_turn += 1;
        self.consecutive_passes = 0;
        self.priority_player = Some(self.active_player);
        self.log_events.push(LogEvent::PlayLand { seat, card_id });
        Ok(())
    }

    /// Changes the state of `qty` members of a battlefield group, merges the result by state,
    /// and keeps the combat declarations pointing at the groups the creatures are now in.
    /// Notes that a land of this card entered under this seat's control this turn.
    pub(crate) fn note_land_arrival(&mut self, card_id: &str, seat: usize) {
        if let Some((_, _, n)) = self
            .lands_arrived_this_turn
            .iter_mut()
            .find(|(id, s, _)| id == card_id && *s == seat)
        {
            *n += &Qty::ONE;
        } else {
            self.lands_arrived_this_turn
                .push((card_id.to_string(), seat, Qty::ONE));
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
                    .and_then(|g| match &g.state.kind {
                        ObjectKind::Card(id) => self.catalog.get(id),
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

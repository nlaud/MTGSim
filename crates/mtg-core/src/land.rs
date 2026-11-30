//! Playing lands (rule 305).

use crate::decision::DecisionError;
use crate::events::{GameEvent, GameEventKind};
use crate::game::*;
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::zone::ZoneId;

impl Game {
    pub(crate) fn execute_play_land(
        &mut self,
        seat: usize,
        group_id: GroupId,
        face_index: usize,
    ) -> Result<(), DecisionError> {
        let new_split_id = self.gen_group_id();
        let split_group = self.players[seat]
            .hand
            .split_off(group_id, &Qty::ONE, new_split_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

        let card_id = match &split_group.state.kind {
            ObjectKind::Card(id) => id.clone(),
            ObjectKind::Token(t) => t.name.clone(),
            ObjectKind::Ability(ab) => ab
                .source_card_id
                .clone()
                .unwrap_or_else(|| "Ability".to_string()),
        };

        self.lki
            .record(group_id, split_group.state.clone(), ZoneId::Hand(seat));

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
                from: ZoneId::Hand(seat),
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

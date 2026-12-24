use crate::decision::Decision;
use crate::decision::DecisionError;
use crate::game::*;
use crate::object::{Group, ObjectKind, ObjectState, PlayerId};
use crate::zone::ZoneId;

impl Game {
    pub(crate) fn apply_create_tokens(
        &mut self,
        seat: usize,
        definition: crate::catalog::TokenDef,
        qty: crate::qty::Qty,
    ) -> Result<(), DecisionError> {
        if seat >= self.players.len() || self.players[seat].lost {
            return Err(DecisionError::WrongSeat);
        }
        if !qty.is_positive() {
            return Err(DecisionError::InsufficientQuantity);
        }
        let definition = crate::keywords::token_with_working_keywords(definition)?;
        self.text_of_added_tokens.read(&definition);
        let mut state = ObjectState::new_token(definition.clone(), PlayerId(seat));
        state.summoning_sick = false;
        let gid = self.gen_group_id();
        self.battlefield
            .insert(state, qty.clone(), crate::PilePin::Unpinned, gid);
        self.bump_characteristics_generation();
        self.decision_log.push(Decision::CreateTokens {
            seat,
            definition: definition.clone(),
            qty: qty.clone(),
        });
        self.log_events.push(LogEvent::CreateTokens {
            seat,
            name: definition.name,
            qty,
        });
        Ok(())
    }

    pub(crate) fn apply_move_objects(
        &mut self,
        from_zone: crate::zone::ZoneId,
        to_zone: crate::zone::ZoneId,
        group_id: crate::object::GroupId,
        qty: crate::qty::Qty,
    ) -> Result<(), DecisionError> {
        match to_zone {
            ZoneId::Hand(s) | ZoneId::Graveyard(s) | ZoneId::Library(s)
                if s >= self.players.len() =>
            {
                return Err(DecisionError::WrongSeat);
            }
            _ => {}
        }
        let new_split_id = self.gen_group_id();
        let split = match from_zone {
            ZoneId::Battlefield => self.battlefield.split_off(group_id, &qty, new_split_id),
            ZoneId::Exile => self.exile.split_off(group_id, &qty, new_split_id),
            ZoneId::Command => self.command.split_off(group_id, &qty, new_split_id),
            ZoneId::Hand(s) => {
                if s >= self.players.len() {
                    return Err(DecisionError::WrongSeat);
                }
                self.players[s].hand.split_off(group_id, &qty, new_split_id)
            }
            _ => {
                return Err(DecisionError::ZoneError(
                    "Arbitrary move from ordered zone not supported in sandbox".to_string(),
                ));
            }
        };

        let mut group = split.ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        if from_zone == ZoneId::Battlefield {
            self.move_combat_members(
                group_id,
                crate::combat::CombatMove::Left(new_split_id),
                &qty,
            );
        }
        if from_zone == ZoneId::Battlefield || to_zone == ZoneId::Battlefield {
            self.bump_characteristics_generation();
        }
        let mut lki_state = group.state.clone();
        let lki_types = (from_zone == ZoneId::Battlefield).then(|| {
            let chars = self.compute_characteristics(&group);
            lki_state.controller = PlayerId(chars.controller);
            self.snapshot_types(group_id, &group.state, &chars)
        });
        self.lki
            .record_with_types(group_id, lki_state, from_zone, lki_types);

        let card_name = match &group.state.kind {
            ObjectKind::Card(id) => self.card_name(id),
            ObjectKind::Token(t) => t.name.clone(),
            ObjectKind::Ability(ab) => ab
                .source_card_id
                .as_deref()
                .map(|id| self.card_name(id))
                .unwrap_or_else(|| "Ability".to_string()),
        };

        if from_zone != to_zone && to_zone != ZoneId::Stack {
            group.state.become_new_object();
            if matches!(to_zone, ZoneId::Hand(_) | ZoneId::Library(_)) {
                group.state.stickers.clear();
            }
        }
        let new_gid = self.gen_group_id();
        match to_zone {
            ZoneId::Battlefield => {
                let controller = group.state.controller.0;
                if from_zone != ZoneId::Battlefield {
                    self.prepare_entering_state(&mut group.state, controller);
                }
                let mut entering = Group::new(new_gid, qty.clone(), group.state);
                if from_zone == ZoneId::Battlefield {
                    entering.timestamps = group.timestamps;
                }
                let landed = self
                    .battlefield
                    .insert_group(entering, crate::PilePin::Unpinned);
                if from_zone != ZoneId::Battlefield {
                    self.note_entering_aura(landed);
                    self.bump_characteristics_generation();
                    for entering in self.counters_of_the_type_line(landed) {
                        self.put_entering_counters(landed, controller, &qty, &entering);
                    }
                }
            }
            ZoneId::Exile => {
                self.exile
                    .insert(group.state, qty.clone(), crate::PilePin::Unpinned, new_gid);
            }
            ZoneId::Command => {
                self.command
                    .insert(group.state, qty.clone(), crate::PilePin::Unpinned, new_gid);
            }
            ZoneId::Hand(s) => {
                self.players[s].hand.insert(
                    group.state,
                    qty.clone(),
                    crate::PilePin::Unpinned,
                    new_gid,
                );
            }
            ZoneId::Graveyard(s) => {
                self.players[s]
                    .graveyard
                    .push_top(Group::new(new_gid, qty.clone(), group.state));
            }
            ZoneId::Library(s) => {
                self.players[s]
                    .library
                    .push_top(Group::new(new_gid, qty.clone(), group.state));
            }
            ZoneId::Stack => {
                self.stack
                    .push_top(Group::new(new_gid, qty.clone(), group.state));
            }
        }

        self.decision_log.push(Decision::MoveObjects {
            from_zone,
            to_zone,
            group_id,
            qty: qty.clone(),
        });
        self.log_events.push(LogEvent::MoveObjects {
            from_zone,
            to_zone,
            card_name,
            qty,
        });
        Ok(())
    }

    pub(crate) fn apply_set_life(
        &mut self,
        seat: usize,
        life: crate::qty::Qty,
    ) -> Result<(), DecisionError> {
        if seat >= self.players.len() || self.players[seat].lost {
            return Err(DecisionError::WrongSeat);
        }
        let delta = &life - &self.players[seat].life;
        self.players[seat].life = life.clone();
        if !delta.is_zero() {
            self.record_life_change(seat, delta);
        }
        self.decision_log.push(Decision::SetLife {
            seat,
            life: life.clone(),
        });
        self.log_events.push(LogEvent::SetLife { seat, life });
        Ok(())
    }
}

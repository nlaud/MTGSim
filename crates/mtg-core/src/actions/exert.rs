use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use mtg_ir::ability::Ability;
use mtg_ir::continuous::ContinuousModification;

impl Game {
    pub(crate) fn exert(
        &mut self,
        state: &mut ObjectState,
        object: GroupId,
        player: usize,
        attacking: bool,
        qty: Qty,
    ) {
        mark_exerted(state, player);
        self.emit_exert(object, player, attacking, qty);
    }

    fn emit_exert(&mut self, object: GroupId, player: usize, attacking: bool, qty: Qty) {
        self.game_events.push(GameEvent {
            kind: GameEventKind::Exert {
                object,
                player,
                attacking,
            },
            qty,
        });
    }

    fn may_exert_as_it_attacks(&self, group: &Group) -> bool {
        let controller = self.effective_controller(group);
        self.abilities_in_play(group).iter().any(|ability| {
            let Ability::Static(sa) = ability else {
                return false;
            };
            sa.modifications
                .contains(&ContinuousModification::MayExertAsItAttacks)
                && sa
                    .condition
                    .as_ref()
                    .is_none_or(|cond| self.eval_condition(cond, controller))
        })
    }

    pub(crate) fn ask_exert_attackers(&mut self) -> bool {
        let options: Vec<GroupId> = self
            .attacks
            .iter()
            .filter_map(|attack| self.battlefield.find(attack.attacker_group))
            .filter(|group| self.may_exert_as_it_attacks(group))
            .map(|group| group.id)
            .collect();
        if options.is_empty() {
            return false;
        }
        self.pending_request = Some(DecisionRequest::ChooseExert {
            seat: self.active_player,
            options,
        });
        true
    }

    pub(crate) fn apply_choose_exert(
        &mut self,
        chosen: Vec<(GroupId, Qty)>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseExert { seat, options }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "No exert choice is pending".into(),
            ));
        };
        for (i, (gid, qty)) in chosen.iter().enumerate() {
            let repeated = chosen[..i].iter().any(|(other, _)| other == gid);
            if repeated || !options.contains(gid) || !qty.is_positive() {
                return Err(DecisionError::InvalidDecision(
                    "That creature cannot be exerted".into(),
                ));
            }
            let group = self
                .battlefield
                .find(*gid)
                .ok_or(DecisionError::ObjectNotFound(gid.0))?;
            if group.qty < *qty {
                return Err(DecisionError::InsufficientQuantity);
            }
        }
        self.pending_request = None;
        for (gid, qty) in &chosen {
            if let Some(object) =
                self.modify_battlefield_state(*gid, qty, |state| mark_exerted(state, seat))
            {
                self.emit_exert(object, seat, true, qty.clone());
            }
        }
        self.decision_log.push(Decision::ChooseExert { chosen });
        self.ask_enlist_attackers();
        Ok(())
    }
}

fn mark_exerted(state: &mut ObjectState, player: usize) {
    if let Err(place) = state.exerted_by.binary_search(&player) {
        state.exerted_by.insert(place, player);
    }
}

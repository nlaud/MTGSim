//! Attach and unattach (rule 701.3).

use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::TargetChoice;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_attach(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Attach { target: _ } = eff else {
            return;
        };
        if let Some(TargetChoice::Object(target_gid)) = context.current_targets.first().cloned() {
            if let Some(target_group) = self.battlefield.find(target_gid) {
                let chars = self.compute_characteristics(target_group);
                let source_gid = context
                    .source_snapshot
                    .as_ref()
                    .map(|s| s.old_group_id)
                    .unwrap_or(context.source);
                // Rule 301.6: a Fortification attaches to a land, other attachments to a creature.
                let fortification = self.battlefield.find(source_gid).is_some_and(|g| {
                    self.compute_characteristics(g)
                        .subtypes
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case("Fortification"))
                });
                // Rule 301.5c: an Equipment that is also a creature cannot equip a creature.
                let creature_equipment = !fortification
                    && self.battlefield.find(source_gid).is_some_and(|g| {
                        self.compute_characteristics(g)
                            .card_types
                            .contains(&CardType::Creature)
                    });
                if creature_equipment {
                    return;
                }
                let wanted = if fortification {
                    CardType::Land
                } else {
                    CardType::Creature
                };
                if chars.card_types.contains(&wanted) && chars.controller == controller {
                    if self.battlefield.groups.iter().any(|g| g.id == source_gid) {
                        let new_pin_id = self.gen_group_id();
                        let actual_target = self
                            .battlefield
                            .pin(target_gid, new_pin_id)
                            .unwrap_or(target_gid);
                        self.modify_battlefield_state(source_gid, &Qty::ONE, |state| {
                            state.attached_to = Some(actual_target);
                            // It gets a new place in the timestamp order (rule 613.7e).
                            state.timestamp = crate::object::Stamp(0);
                        });
                        self.bump_characteristics_generation();
                        self.game_events.push(GameEvent {
                            kind: GameEventKind::Attached {
                                attachment: source_gid,
                                target: Some(actual_target),
                            },
                            qty: Qty::ONE,
                        });
                    }
                }
            }
        }
    }

    /// Attaches the token that the effect before created to the chosen target.
    pub(crate) fn action_attach_created_token(
        &mut self,
        eff: &Effect,
        _controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::AttachCreatedToken { .. } = eff else {
            return;
        };
        let (Some(token), Some(TargetChoice::Object(target_gid))) = (
            self.last_created_token.take(),
            context.current_targets.first().cloned(),
        ) else {
            return;
        };
        if self.battlefield.find(target_gid).is_none() || self.battlefield.find(token).is_none() {
            return;
        }
        let new_pin_id = self.gen_group_id();
        let actual_target = self
            .battlefield
            .pin(target_gid, new_pin_id)
            .unwrap_or(target_gid);
        self.modify_battlefield_state(token, &Qty::ONE, |state| {
            state.attached_to = Some(actual_target);
        });
        self.bump_characteristics_generation();
        self.game_events.push(GameEvent {
            kind: GameEventKind::Attached {
                attachment: token,
                target: Some(actual_target),
            },
            qty: Qty::ONE,
        });
    }

    pub(crate) fn action_unattach(
        &mut self,
        eff: &Effect,
        _controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Unattach = eff else {
            return;
        };
        let source_gid = context
            .source_snapshot
            .as_ref()
            .map(|s| s.old_group_id)
            .unwrap_or(context.source);
        if self.battlefield.groups.iter().any(|g| g.id == source_gid) {
            self.modify_battlefield_state(source_gid, &Qty::ONE, |state| {
                state.attached_to = None;
            });
            self.bump_characteristics_generation();
            self.game_events.push(GameEvent {
                kind: GameEventKind::Unattached {
                    attachment: source_gid,
                },
                qty: Qty::ONE,
            });
        }
    }
}

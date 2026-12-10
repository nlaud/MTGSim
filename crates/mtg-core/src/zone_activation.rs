//! Activated abilities that work from the graveyard (rule 113.6j): an ability with a cost that
//! can't be paid while the object is on the battlefield, such as exiling the card from the
//! graveyard, works from any zone in which the cost can be paid.

use crate::decision::{Decision, DecisionError, PriorityAction};
use crate::game::{Game, PendingActivation, PendingCast};
use crate::object::{GroupId, ObjectKind, TargetChoice};
use crate::qty::Qty;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::ability::{Ability, ActivationRestriction};
use mtg_ir::cost::Cost;
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::Value;

impl Game {
    /// The abilities of cards in the graveyard of `seat` that the seat may activate now.
    pub(crate) fn graveyard_activation_actions(&self, seat: usize) -> Vec<PriorityAction> {
        use crate::turn::Step;
        let sorcery_timing = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain)
            && seat == self.active_player
            && self.stack.runs.is_empty();
        let mut actions = Vec::new();
        for run in &self.players[seat].graveyard.runs {
            let ObjectKind::Card(card_id) = &run.state.kind else {
                continue;
            };
            let Some(def) = self.catalog.peek(card_id) else {
                continue;
            };
            let card = ObjectSnapshot {
                old_group_id: run.id,
                state: run.state.clone(),
                zone: ZoneId::Graveyard(seat),
                types: None,
            };
            if self.activation_prohibited_off_battlefield(&card) {
                continue;
            }
            for (index, ability) in def.active_face(&run.state).abilities.iter().enumerate() {
                let Ability::Activated {
                    costs,
                    effects,
                    restrictions,
                    ..
                } = ability
                else {
                    continue;
                };
                if !costs.contains(&Cost::ExileSelfFromGraveyard) {
                    continue;
                }
                if restrictions.contains(&ActivationRestriction::SorcerySpeed) && !sorcery_timing {
                    continue;
                }
                let mut mana = ManaCost::default();
                for cost in costs {
                    if let Cost::Mana(mc) = cost {
                        mana = mana.add(mc);
                    }
                }
                if !self.can_afford(seat, &mana) {
                    continue;
                }
                let specs: Vec<_> = effects
                    .iter()
                    .filter_map(|eff| eff.target_spec().cloned())
                    .collect();
                if !self.targets_choosable(seat, Some(run.id), &specs) {
                    continue;
                }
                actions.push(PriorityAction::ActivateAbility {
                    group_id: run.id,
                    ability_index: index,
                    qty: Qty::ONE,
                    is_mana_ability: false,
                });
            }
        }
        actions
    }

    /// Starts activating an ability of a card in the graveyard.
    pub(crate) fn begin_zone_activation(
        &mut self,
        seat: usize,
        group_id: GroupId,
        ability_index: usize,
    ) -> Result<(), DecisionError> {
        let group = self.players[seat]
            .graveyard
            .find(group_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?
            .clone();
        let ability = self
            .get_card_def(&group.state.kind)
            .and_then(|def| {
                def.active_face(&group.state)
                    .abilities
                    .get(ability_index)
                    .cloned()
            })
            .filter(|a| matches!(a, Ability::Activated { .. }))
            .ok_or_else(|| DecisionError::InvalidDecision("Not an activated ability".into()))?;
        let mut checkpoint = self.clone();
        checkpoint.cast_checkpoint = None;
        checkpoint.decision_log = Vec::new();
        self.cast_checkpoint = Some(Box::new(checkpoint));
        let activation = PendingActivation {
            source_group_id: group_id,
            ability_index,
            qty: Qty::ONE,
            ability,
            source_snapshot: ObjectSnapshot {
                old_group_id: group_id,
                state: group.state,
                zone: ZoneId::Graveyard(seat),
                types: None,
            },
            chosen_modes: Vec::new(),
            x_value: None,
            granter: None,
            copy_link: None,
        };
        self.pending_cast = Some(PendingCast {
            activation: Some(activation),
            ..PendingCast::new(seat, group_id)
        });
        self.advance_cast(seat)?;
        self.decision_log.push(Decision::ActivateAbility {
            group_id,
            ability_index,
            qty: Qty::ONE,
            color_choices: None,
        });
        Ok(())
    }

    /// Pays the costs of an ability of a card in the graveyard once its targets are chosen.
    pub(crate) fn finish_zone_activation(
        &mut self,
        seat: usize,
        targets: Vec<TargetChoice>,
    ) -> Result<(), DecisionError> {
        let Some(pending) = self.pending_cast.as_ref() else {
            return Ok(());
        };
        let Some(activation) = pending.activation.clone() else {
            return Ok(());
        };
        let x = pending
            .x_value
            .as_ref()
            .and_then(|q| q.to_i64())
            .unwrap_or(0)
            .max(0) as u32;
        let Ability::Activated { costs, .. } = &activation.ability else {
            return Ok(());
        };
        let mut mana = ManaCost::default();
        for cost in costs {
            match cost {
                Cost::Mana(mc) => mana = mana.add(&mc.apply_x(x)),
                Cost::PayLife(Value::Fixed(q)) => self.pay_life(seat, q),
                Cost::ExileSelfFromGraveyard => {
                    self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                        object: activation.source_group_id,
                        from: ZoneId::Graveyard(seat),
                        to: ZoneId::Exile,
                        qty: Qty::ONE,
                    });
                }
                _ => {}
            }
        }
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.cost = mana;
            pending.chosen_targets = targets;
            pending.targets_chosen = true;
        }
        self.continue_payment()
    }
}

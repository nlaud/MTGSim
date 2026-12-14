use crate::decision::{DecisionError, PriorityAction, SpecialActionKind};
use crate::game::{Game, LogEvent};
use crate::mana_by_hand::Payment;
use crate::object::{GroupId, ObjectKind};
use crate::zone::ZoneId;
use mtg_ir::ability::{Ability, SpecialAction};
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::mana::ManaCost;

impl Game {
    pub(crate) fn end_aura_effect_cost(&self, group: &crate::object::Group) -> Option<ManaCost> {
        let ObjectKind::Card(ref card_id) = group.state.kind else {
            return None;
        };
        let active = self.continuous_effects.iter().any(|r| {
            r.source == group.id
                && r.duration == EffectDuration::UntilSourceLeaves
                && r.modification == ContinuousModification::LoseTapActivatedAbilities
                && group.state.applied_effects.contains(&r.id)
        });
        if !active {
            return None;
        }
        let def = self.catalog.peek(card_id)?;
        def.active_face(&group.state)
            .abilities
            .iter()
            .find_map(|ability| {
                ability.effects().iter().find_map(|e| match e {
                    Effect::BecomeAura { end_cost } => Self::special_action_mana(end_cost),
                    _ => None,
                })
            })
    }

    fn special_action_mana(cost: &[Cost]) -> Option<ManaCost> {
        let mut total = ManaCost::default();
        for c in cost {
            match c {
                Cost::Mana(mc) => total = total.add(mc),
                _ => return None,
            }
        }
        Some(total)
    }

    pub(crate) fn special_action_choices(&self, seat: usize) -> Vec<PriorityAction> {
        let mut actions = Vec::new();
        for group in &self.players[seat].hand.groups {
            let ObjectKind::Card(ref card_id) = group.state.kind else {
                continue;
            };
            let Some(def) = self.catalog.peek(card_id) else {
                continue;
            };
            for (index, ability) in def.active_face(&group.state).abilities.iter().enumerate() {
                if matches!(ability, Ability::SpecialAction(SpecialAction::DiscardSelf)) {
                    actions.push(PriorityAction::Special {
                        group_id: group.id,
                        action: SpecialActionKind::UseAbility {
                            ability_index: index,
                        },
                    });
                }
            }
        }
        for group in &self.battlefield.groups {
            let controller = self.effective_controller(group);
            if controller == seat
                && let Some(cost) = self.end_aura_effect_cost(group)
                && self.can_afford(seat, &cost)
            {
                actions.push(PriorityAction::Special {
                    group_id: group.id,
                    action: SpecialActionKind::EndEffect,
                });
            }
            let offered: Vec<(usize, Vec<Cost>, bool)> =
                self.with_characteristics(group, |chars| {
                    chars
                        .abilities
                        .iter()
                        .enumerate()
                        .filter_map(|(index, ability)| match ability {
                            Ability::SpecialAction(SpecialAction::IgnorePreviousStatic {
                                cost,
                                any_player,
                            }) => Some((index, cost.clone(), *any_player)),
                            _ => None,
                        })
                        .collect()
                });
            for (index, cost, any_player) in offered {
                if (!any_player && controller != seat)
                    || self.static_ignored(group.id, index.wrapping_sub(1), seat)
                {
                    continue;
                }
                if Self::special_action_mana(&cost).is_some_and(|mc| self.can_afford(seat, &mc)) {
                    actions.push(PriorityAction::Special {
                        group_id: group.id,
                        action: SpecialActionKind::UseAbility {
                            ability_index: index,
                        },
                    });
                }
            }
        }
        actions
    }

    pub(crate) fn static_ignored(&self, source: GroupId, index: usize, player: usize) -> bool {
        self.ignored_statics.contains(&(source, index, player))
    }

    pub(crate) fn pay_for_special(
        &mut self,
        seat: usize,
        cost: &ManaCost,
        group_id: GroupId,
        special: SpecialActionKind,
    ) -> Result<Payment, DecisionError> {
        self.pay_for_action(
            seat,
            cost,
            crate::decision::Decision::Special { group_id, special },
        )
    }

    pub(crate) fn end_effect_by_cost(
        &mut self,
        seat: usize,
        group_id: GroupId,
    ) -> Result<Payment, DecisionError> {
        let mana = self
            .battlefield
            .find(group_id)
            .and_then(|group| self.end_aura_effect_cost(group))
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        if self.pay_for_special(seat, &mana, group_id, SpecialActionKind::EndEffect)?
            == Payment::ByHand
        {
            return Ok(Payment::ByHand);
        }
        let ids: Vec<_> = self
            .continuous_effects
            .iter()
            .filter(|r| r.source == group_id && r.duration == EffectDuration::UntilSourceLeaves)
            .map(|r| r.id)
            .collect();
        self.continuous_effects.retain(|r| !ids.contains(&r.id));
        let _ = self.modify_battlefield_state(group_id, &crate::qty::Qty::ONE, |state| {
            state.applied_effects.retain(|id| !ids.contains(id));
        });
        self.set_attachment(group_id, &crate::qty::Qty::ONE, None);
        self.bump_characteristics_generation();
        self.log_events.push(LogEvent::Note(format!(
            "Seat {} pays to end an effect",
            seat + 1
        )));
        Ok(Payment::Paid)
    }

    pub(crate) fn use_special_ability(
        &mut self,
        seat: usize,
        group_id: GroupId,
        ability_index: usize,
    ) -> Result<Payment, DecisionError> {
        if self.players[seat].hand.find(group_id).is_some() {
            let qty = crate::qty::Qty::ONE;
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                under: None,
                object: group_id,
                from: ZoneId::Hand(seat),
                to: ZoneId::Graveyard(seat),
                qty: qty.clone(),
            });
            self.game_events.push(crate::events::GameEvent {
                kind: crate::events::GameEventKind::Discard {
                    player: seat,
                    card: Some(group_id),
                },
                qty,
            });
            self.log_events.push(LogEvent::Note(format!(
                "Seat {} discards a card as a special action",
                seat + 1
            )));
        } else if let Some(group) = self.battlefield.find(group_id) {
            let abilities = self.abilities_in_play(group);
            let Some(Ability::SpecialAction(SpecialAction::IgnorePreviousStatic { cost, .. })) =
                abilities.get(ability_index)
            else {
                return Err(DecisionError::ObjectNotFound(group_id.0));
            };
            let mana = Self::special_action_mana(cost).unwrap_or_default();
            let special = SpecialActionKind::UseAbility { ability_index };
            if self.pay_for_special(seat, &mana, group_id, special)? == Payment::ByHand {
                return Ok(Payment::ByHand);
            }
            self.ignored_statics
                .push((group_id, ability_index.wrapping_sub(1), seat));
            self.log_events.push(LogEvent::Note(format!(
                "Seat {} pays to ignore a static ability until end of turn",
                seat + 1
            )));
        } else {
            return Err(DecisionError::ObjectNotFound(group_id.0));
        }
        Ok(Payment::Paid)
    }
}

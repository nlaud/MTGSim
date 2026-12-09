//! Special actions an object gives its player (rules 116.2d and 116.2e): discarding a card any
//! time the player has priority, and paying to ignore a static ability until end of turn.

use crate::decision::{DecisionError, PriorityAction, SpecialActionKind};
use crate::game::{Game, LogEvent};
use crate::object::{GroupId, ObjectKind};
use crate::zone::ZoneId;
use mtg_ir::ability::{Ability, SpecialAction};
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::mana::ManaCost;

impl Game {
    /// The cost to end the effect that made the permanent an Aura, while that effect lasts.
    pub(crate) fn end_effect_cost(&self, group: &crate::object::Group) -> Option<ManaCost> {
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

    /// The mana a list of costs asks for, when it asks for nothing else.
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

    /// The special actions `seat` may take now, from cards in its hand and from permanents
    /// anyone controls.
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
            // An effect the player may end by paying a cost, any time they have priority
            // (rule 116.2c).
            if controller == seat
                && let Some(cost) = self.end_effect_cost(group)
                && self.can_afford(seat, &cost)
            {
                actions.push(PriorityAction::Special {
                    group_id: group.id,
                    action: SpecialActionKind::EndEffect,
                });
            }
            // Only the special actions are copied out: most permanents have none.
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

    /// Whether `player` ignores the static ability of this source at this index this turn
    /// (rule 116.2d).
    pub(crate) fn static_ignored(&self, source: GroupId, index: usize, player: usize) -> bool {
        self.ignored_statics.contains(&(source, index, player))
    }

    /// Pays for a special action of a card or permanent (rule 116.2). Returns false while the
    /// player still has to pay.
    pub(crate) fn pay_for_special(
        &mut self,
        seat: usize,
        cost: &ManaCost,
        group_id: GroupId,
        special: SpecialActionKind,
    ) -> Result<bool, DecisionError> {
        self.pay_for_action(
            seat,
            cost,
            crate::decision::Decision::Special { group_id, special },
        )
    }

    /// Pays to end an effect of the permanent, which is a creature again (rule 116.2c). Returns
    /// false while the player still has to pay.
    pub(crate) fn end_effect_by_cost(
        &mut self,
        seat: usize,
        group_id: GroupId,
    ) -> Result<bool, DecisionError> {
        let mana = self
            .battlefield
            .find(group_id)
            .and_then(|group| self.end_effect_cost(group))
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        if !self.pay_for_special(seat, &mana, group_id, SpecialActionKind::EndEffect)? {
            return Ok(false);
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
        Ok(true)
    }

    /// Takes the special action that an ability of the card or permanent allows. Returns false
    /// while the player still has to pay.
    pub(crate) fn use_special_ability(
        &mut self,
        seat: usize,
        group_id: GroupId,
        ability_index: usize,
    ) -> Result<bool, DecisionError> {
        if self.players[seat].hand.find(group_id).is_some() {
            // Discarding the card, any time the player has priority (rule 116.2e).
            let qty = crate::qty::Qty::ONE;
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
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
            if !self.pay_for_special(seat, &mana, group_id, special)? {
                return Ok(false);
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
        Ok(true)
    }
}

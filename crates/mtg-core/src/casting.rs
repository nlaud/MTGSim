use crate::decision::{DecisionError, DecisionRequest};
use crate::game::{Game, LogEvent, PendingActivation, PendingCast};
use crate::mana_payment::{ManaSource, SourceMana, plan_payment, unpaid_part};
use crate::object::{
    AbilityKind, AbilityOnStack, Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice,
};
use crate::qty::Qty;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::{ChoiceMode, ManaProduction};
use mtg_ir::obj_ref::{CounterKind, Value};

/// Which mana abilities may pay a cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourceUse {
    /// Abilities whose only cost is tapping the source, which auto pay may activate.
    TapOnly,
    /// Also abilities that sacrifice the source, which the player may activate by hand.
    AnyManaAbility,
}

impl Game {
    pub(crate) fn finish_cast(
        &mut self,
        seat: usize,
        spell_group_id: GroupId,
        targets: Vec<TargetChoice>,
    ) -> Result<(), DecisionError> {
        if let Some(ref mut pending) = self.pending_cast {
            pending.chosen_targets = targets.clone();
        }
        let group = self.players[seat]
            .hand
            .find(spell_group_id)
            .ok_or(DecisionError::ObjectNotFound(spell_group_id.0))?;
        let card_id = match &group.state.kind {
            ObjectKind::Card(id) => id.clone(),
            _ => {
                return Err(DecisionError::InvalidDecision(
                    "Token cannot be cast".to_string(),
                ));
            }
        };
        let def = self
            .catalog
            .get(&card_id)
            .ok_or(DecisionError::ObjectNotFound(spell_group_id.0))?;

        // Pay additional costs (sacrifice)
        for cost in &def.face.additional_costs {
            if let Cost::Sacrifice { filter, .. } = cost {
                let match_id = self
                    .battlefield
                    .groups
                    .iter()
                    .find(|g| {
                        g.state.controller.0 == seat && self.matches_filter_static(g, filter, seat)
                    })
                    .map(|g| g.id)
                    .ok_or_else(|| {
                        DecisionError::InvalidDecision("No sacrifice target".to_string())
                    })?;

                let sac_split_id = self.gen_group_id();
                let sac_group = self
                    .battlefield
                    .split_off(match_id, &Qty::ONE, sac_split_id)
                    .ok_or(DecisionError::ObjectNotFound(match_id.0))?;
                self.lki
                    .record(match_id, sac_group.state.clone(), ZoneId::Battlefield);
                let new_gid = self.gen_group_id();
                self.players[seat].graveyard.push_top(Group::new(
                    new_gid,
                    Qty::ONE,
                    sac_group.state,
                ));
            }
        }

        if let Some(ref mut pending) = self.pending_cast {
            pending.cost = def.face.mana_cost.clone().unwrap_or_default();
        }
        self.continue_payment()
    }

    /// Pays the pending cast from the mana pool once the pool covers the cost, and puts the
    /// spell on the stack. Until then it asks for payment, showing the part still unpaid, so
    /// mana the player adds by hand counts toward the cost.
    pub(crate) fn continue_payment(&mut self) -> Result<(), DecisionError> {
        let pending = self
            .pending_cast
            .clone()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;
        let seat = pending.seat;
        let cost = pending.cost;
        if self.players[seat].mana_pool.pay(&cost) {
            if let Some(activation) = pending.activation {
                self.put_ability_on_stack(seat, activation, pending.chosen_targets)?;
            } else {
                self.put_spell_on_stack(seat, pending.spell_group_id, pending.chosen_targets)?;
            }
            self.pending_cast = None;
            self.pending_request = None;
            return Ok(());
        }
        let can_auto = self.can_auto_pay(seat, &cost);
        self.pending_request = Some(DecisionRequest::PayMana {
            seat,
            remaining: unpaid_part(&self.players[seat].mana_pool, &cost),
            cost,
            mana_pool: Box::new(self.players[seat].mana_pool.clone()),
            can_auto_pay: can_auto,
            mana_abilities: self.mana_ability_actions(seat),
        });
        Ok(())
    }

    /// Whether the player can pay `cost` from the pool and mana abilities, including ones that
    /// sacrifice their source. This decides whether a spell is castable.
    pub(crate) fn can_afford(&self, seat: usize, cost: &ManaCost) -> bool {
        let sources = self.mana_sources(seat, SourceUse::AnyManaAbility, &[]);
        plan_payment(&self.players[seat].mana_pool, &sources, cost).is_some()
    }

    /// Whether auto pay can pay `cost` by tapping sources only. It never sacrifices a permanent.
    pub(crate) fn can_auto_pay(&self, seat: usize, cost: &ManaCost) -> bool {
        let sources = self.mana_sources(seat, SourceUse::TapOnly, &[]);
        plan_payment(&self.players[seat].mana_pool, &sources, cost).is_some()
    }

    /// The player's untapped mana sources whose only costs fit `usage` and whose effects only add
    /// mana. A source that `targeted` names is marked to be tapped last, because tapping it moves
    /// it to a new group and the target would be lost.
    pub(crate) fn mana_sources(
        &self,
        seat: usize,
        usage: SourceUse,
        targeted: &[TargetChoice],
    ) -> Vec<ManaSource> {
        let mut sources = Vec::new();
        for g in &self.battlefield.groups {
            if g.state.controller.0 != seat || !self.can_pay_tap_cost(g) {
                continue;
            }
            let Some(def) = self.get_card_def(&g.state.kind) else {
                continue;
            };
            for ab in &def.face.abilities {
                let Ability::Activated {
                    costs,
                    effects,
                    is_mana_ability: true,
                    ..
                } = ab
                else {
                    continue;
                };
                let costs_fit = costs.iter().all(|c| match usage {
                    SourceUse::TapOnly => matches!(c, Cost::Tap),
                    SourceUse::AnyManaAbility => matches!(c, Cost::Tap | Cost::SacrificeSelf),
                });
                if !costs_fit || !costs.contains(&Cost::Tap) {
                    continue;
                }
                let [Effect::AddMana { mana, .. }] = effects.as_slice() else {
                    continue;
                };
                let mana = match mana {
                    ManaProduction::Fixed(cost) => SourceMana::Fixed(cost.clone()),
                    ManaProduction::Flexible {
                        amount,
                        options,
                        mode,
                    } => {
                        let context = self.ability_context(g.id, &g.state);
                        let amount = self.eval_context_value(amount, &context);
                        let Some(amount) = amount.to_usize().and_then(|n| u32::try_from(n).ok())
                        else {
                            continue;
                        };
                        // All the mana must be one color: the plan could mix colors, so leave
                        // such a source to the player.
                        if *mode == ChoiceMode::Same && amount > 1 && options.len() > 1 {
                            continue;
                        }
                        SourceMana::Choice {
                            amount,
                            options: options.clone(),
                        }
                    }
                };
                sources.push(ManaSource {
                    group: g.id,
                    qty: g.qty.clone(),
                    mana,
                    keep_untapped: targeted.contains(&TargetChoice::Object(g.id)),
                });
                break;
            }
        }
        sources
    }

    /// Taps the player's mana sources to pay `cost`, then pays it from the pool.
    pub(crate) fn auto_pay_mana(
        &mut self,
        seat: usize,
        cost: &ManaCost,
        targeted: &[TargetChoice],
    ) -> Result<(), DecisionError> {
        let sources = self.mana_sources(seat, SourceUse::TapOnly, targeted);
        let plan = plan_payment(&self.players[seat].mana_pool, &sources, cost)
            .ok_or_else(|| DecisionError::InvalidDecision("Could not pay mana cost".to_string()))?;
        for tap in plan.taps {
            let new_split_id = self.gen_group_id();
            let mut split = self
                .battlefield
                .split_off(tap.group, &Qty::ONE, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(tap.group.0))?;
            split.state.tapped = true;
            // A land the spell targets keeps its group, pinned, so the target stays legal.
            // Every other land joins the pile of its tapped copies.
            let targeted_land = targeted.contains(&TargetChoice::Object(tap.group));
            let keep_id = split.id;
            self.battlefield
                .insert(split.state, Qty::ONE, targeted_land, keep_id);
            for color in tap.mana {
                self.players[seat].mana_pool.add(color, &Qty::ONE);
            }
        }
        if !self.players[seat].mana_pool.pay(cost) {
            return Err(DecisionError::InvalidDecision(
                "Could not pay mana cost".to_string(),
            ));
        }
        Ok(())
    }

    pub(crate) fn put_spell_on_stack(
        &mut self,
        seat: usize,
        spell_group_id: GroupId,
        targets: Vec<TargetChoice>,
    ) -> Result<(), DecisionError> {
        self.cast_checkpoint = None;
        let new_split_id = self.gen_group_id();
        let split_group = self.players[seat]
            .hand
            .split_off(spell_group_id, &Qty::ONE, new_split_id)
            .ok_or(DecisionError::ObjectNotFound(spell_group_id.0))?;

        let card_id = match &split_group.state.kind {
            ObjectKind::Card(id) => id.clone(),
            _ => {
                return Err(DecisionError::InvalidDecision(
                    "Token cannot be cast".to_string(),
                ));
            }
        };

        self.lki.record(
            spell_group_id,
            split_group.state.clone(),
            ZoneId::Hand(seat),
        );

        let mut stack_state = split_group.state;
        stack_state.targets = targets;

        let new_gid = self.gen_group_id();
        self.stack
            .push_top(Group::new(new_gid, Qty::ONE, stack_state));
        self.stack_just_resolved = false;

        self.consecutive_passes = 0;
        self.priority_player = Some(self.active_player);
        self.log_events.push(LogEvent::CastSpell {
            seat,
            card_id: card_id.clone(),
        });
        self.players[seat].spells_cast_this_turn += 1;
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::SpellCast {
                spell: new_gid,
                card_id: Some(card_id),
                caster: seat,
                from_zone: Some(ZoneId::Hand(seat)),
            },
            qty: Qty::ONE,
        });
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::ZoneChange {
                object: new_gid,
                from: ZoneId::Hand(seat),
                to: ZoneId::Stack,
            },
            qty: Qty::ONE,
        });
        Ok(())
    }

    pub(crate) fn finish_activation(
        &mut self,
        seat: usize,
        group_id: GroupId,
        ability_index: usize,
        qty: Qty,
        targets: Vec<TargetChoice>,
    ) -> Result<(), DecisionError> {
        if let Some(ref mut pending) = self.pending_cast {
            pending.chosen_targets = targets.clone();
        }
        let group = self
            .battlefield
            .find(group_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        if group.qty < qty {
            return Err(DecisionError::InsufficientQuantity);
        }
        let def = self
            .get_card_def(&group.state.kind)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        let ability = def
            .face
            .abilities
            .get(ability_index)
            .ok_or_else(|| DecisionError::InvalidDecision("Ability not found".to_string()))?;
        let Ability::Activated {
            costs,
            effects,
            is_mana_ability,
            restrictions,
        } = ability.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not an activated ability".to_string(),
            ));
        };

        // Split off qty for this activation
        let new_split_id = self.gen_group_id();
        let mut split_group = self
            .battlefield
            .split_off(group_id, &qty, new_split_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        let source_snapshot = ObjectSnapshot {
            old_group_id: group_id,
            state: split_group.state.clone(),
            zone: ZoneId::Battlefield,
        };

        let mut mana_cost = ManaCost::default();
        let mut sacrificed = false;

        // Track activation on this permanent
        *split_group
            .state
            .activations_this_turn
            .entry(ability_index)
            .or_insert(0) += 1;

        for cost in &costs {
            match cost {
                Cost::Tap => {
                    split_group.state.tapped = true;
                }
                Cost::Loyalty(delta) => {
                    split_group.state.loyalty_activated_this_turn = true;
                    let current = split_group
                        .state
                        .counters
                        .get(&CounterKind::Loyalty)
                        .cloned()
                        .unwrap_or(Qty::ZERO);
                    if *delta >= 0 {
                        split_group
                            .state
                            .counters
                            .insert(CounterKind::Loyalty, &current + &Qty::Small(*delta));
                    } else {
                        let minus = -*delta;
                        split_group
                            .state
                            .counters
                            .insert(CounterKind::Loyalty, &current - &Qty::Small(minus));
                    }
                }
                Cost::SacrificeSelf => {
                    sacrificed = true;
                }
                Cost::Sacrifice { filter, .. } => {
                    let match_id = self
                        .battlefield
                        .groups
                        .iter()
                        .find(|g| {
                            g.state.controller.0 == seat
                                && self.matches_filter_static(g, filter, seat)
                        })
                        .map(|g| g.id)
                        .ok_or_else(|| {
                            DecisionError::InvalidDecision("No sacrifice target".to_string())
                        })?;

                    let sac_split_id = self.gen_group_id();
                    let sac_group = self
                        .battlefield
                        .split_off(match_id, &Qty::ONE, sac_split_id)
                        .ok_or(DecisionError::ObjectNotFound(match_id.0))?;
                    self.lki
                        .record(match_id, sac_group.state.clone(), ZoneId::Battlefield);
                    let new_gid = self.gen_group_id();
                    self.players[seat].graveyard.push_top(Group::new(
                        new_gid,
                        Qty::ONE,
                        sac_group.state,
                    ));
                }
                Cost::PayLife(val) => {
                    if let Value::Fixed(q) = val {
                        self.players[seat].life -= q;
                    }
                }
                Cost::Mana(mc) => {
                    mana_cost.generic += mc.generic;
                    mana_cost.white += mc.white;
                    mana_cost.blue += mc.blue;
                    mana_cost.black += mc.black;
                    mana_cost.red += mc.red;
                    mana_cost.green += mc.green;
                    mana_cost.colorless += mc.colorless;
                }
                Cost::Crew(power) => {
                    let mut needed = *power as i32;
                    let mut to_tap: Vec<(GroupId, Qty)> = Vec::new();
                    for g in &self.battlefield.groups {
                        if needed <= 0 {
                            break;
                        }
                        if g.state.controller.0 == seat && !g.state.tapped {
                            let chars = self.compute_characteristics(g);
                            if chars.card_types.contains(&CardType::Creature) {
                                if let Some(p) = chars.power {
                                    if p > 0 {
                                        let count = ((needed + p - 1) / p) as i64;
                                        let avail = g.qty.to_i64().unwrap_or(1);
                                        let take = count.min(avail);
                                        to_tap.push((g.id, Qty::Small(take)));
                                        needed -= p * (take as i32);
                                    }
                                }
                            }
                        }
                    }
                    for (gid, qty) in to_tap {
                        self.modify_battlefield_state(gid, &qty, |s| s.tapped = true);
                        self.game_events.push(crate::events::GameEvent {
                            kind: crate::events::GameEventKind::BecomesTapped { object: gid },
                            qty,
                        });
                    }
                    self.game_events.push(crate::events::GameEvent {
                        kind: crate::events::GameEventKind::Crew { vehicle: group_id },
                        qty: Qty::ONE,
                    });
                }
            }
        }

        if sacrificed {
            self.lki
                .record(group_id, split_group.state.clone(), ZoneId::Battlefield);
            let new_gid = self.gen_group_id();
            self.players[seat].graveyard.push_top(Group::new(
                new_gid,
                qty.clone(),
                split_group.state,
            ));
        } else {
            let keep_id = split_group.id;
            self.battlefield
                .insert(split_group.state, qty.clone(), false, keep_id);
        }

        let pending_activation = PendingActivation {
            source_group_id: group_id,
            ability_index,
            qty: qty.clone(),
            ability: Ability::Activated {
                costs,
                effects,
                is_mana_ability,
                restrictions,
            },
            source_snapshot,
        };

        if let Some(ref mut pending) = self.pending_cast {
            pending.cost = mana_cost;
            pending.activation = Some(pending_activation);
        } else {
            self.pending_cast = Some(PendingCast {
                seat,
                spell_group_id: group_id,
                chosen_targets: targets,
                cost: mana_cost,
                activation: Some(pending_activation),
            });
        }

        self.continue_payment()
    }

    pub(crate) fn put_ability_on_stack(
        &mut self,
        seat: usize,
        activation: PendingActivation,
        targets: Vec<TargetChoice>,
    ) -> Result<(), DecisionError> {
        self.cast_checkpoint = None;
        let source_card_id = match &activation.source_snapshot.state.kind {
            ObjectKind::Card(id) => Some(id.clone()),
            _ => None,
        };
        let effects = match &activation.ability {
            Ability::Activated { effects, .. } => effects.clone(),
            _ => Vec::new(),
        };

        let ab_on_stack = AbilityOnStack {
            source_group_id: activation.source_group_id,
            source_card_id,
            source_snapshot: Some(Box::new(activation.source_snapshot)),
            ability_index: Some(activation.ability_index),
            ability: Some(activation.ability),
            kind: AbilityKind::Activated,
            controller: PlayerId(seat),
            targets: targets.clone(),
            chosen_modes: Vec::new(),
            x_value: None,
            effects,
            trigger_context: None,
        };

        let mut stack_state = ObjectState::new_ability(ab_on_stack, PlayerId(seat));
        stack_state.targets = targets;

        let new_gid = self.gen_group_id();
        self.stack
            .push_top(Group::new(new_gid, activation.qty.clone(), stack_state));
        self.stack_just_resolved = false;
        self.consecutive_passes = 0;
        self.priority_player = Some(self.active_player);
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::AbilityActivated {
                source: activation.source_group_id,
                is_mana: false,
            },
            qty: activation.qty,
        });
        Ok(())
    }
}

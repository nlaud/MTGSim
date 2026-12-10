//! Activating abilities and crewing (rules 602 and 702.122).

use crate::decision::DecisionError;
use crate::decision::{Decision, DecisionRequest, PriorityAction};
use crate::game::validate_color_choices;
use crate::game::*;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::cost::Cost;
use mtg_ir::mana_production::{ChoiceMode, ManaProduction};
use mtg_ir::obj_ref::Value;
use mtg_ir::{Ability, CardType};

impl Game {
    pub(crate) fn apply_activate_ability(
        &mut self,
        group_id: crate::object::GroupId,
        ability_index: usize,
        qty: crate::qty::Qty,
        color_choices: Option<Vec<(mtg_ir::mana::ManaColor, crate::qty::Qty)>>,
    ) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let mut resume_request: Option<DecisionRequest> = None;
        let seat = match req {
            DecisionRequest::Priority { seat, actions, .. } => {
                if !actions.iter().any(|a| matches!(a, PriorityAction::ActivateAbility { group_id: g, ability_index: idx, .. } if *g == group_id && *idx == ability_index)) {
                    return Err(DecisionError::InvalidDecision("Cannot activate ability".to_string()));
                }
                *seat
            }
            DecisionRequest::PayMana {
                seat,
                mana_abilities,
                ..
            }
            | DecisionRequest::ModifyDieRoll {
                seat,
                mana_abilities,
                ..
            } => {
                if !mana_abilities.iter().any(|a| matches!(a, PriorityAction::ActivateAbility { group_id: g, ability_index: idx, .. } if *g == group_id && *idx == ability_index)) {
                    return Err(DecisionError::InvalidDecision("Cannot activate ability".to_string()));
                }
                *seat
            }
            // A player given the option to pay mana during resolution may activate mana
            // abilities before taking that action (rule 608.2g).
            DecisionRequest::PayUnless { seat, .. } | DecisionRequest::PayWard { seat, .. } => {
                let seat = *seat;
                let mana_abilities = self.mana_ability_actions(seat);
                if !mana_abilities.iter().any(|a| matches!(a, PriorityAction::ActivateAbility { group_id: g, ability_index: idx, .. } if *g == group_id && *idx == ability_index)) {
                    return Err(DecisionError::InvalidDecision("Only mana abilities can be activated now".to_string()));
                }
                resume_request = Some(req.clone());
                seat
            }
            _ => {
                return Err(DecisionError::InvalidDecision(
                    "Cannot activate ability now".to_string(),
                ));
            }
        };

        // An ability that works from the graveyard (rule 113.6j).
        if self.battlefield.find(group_id).is_none()
            && self.players[seat].graveyard.find(group_id).is_some()
        {
            return self.begin_zone_activation(seat, group_id, ability_index);
        }

        let group = self
            .battlefield
            .find(group_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?
            .clone();
        if group.qty < qty {
            return Err(DecisionError::InsufficientQuantity);
        }

        if !self.has_card_def(&group.state.kind) {
            return Err(DecisionError::ObjectNotFound(group_id.0));
        }
        let (ability, granter_id, copy_link) = self
            .ability_with_link(&group, ability_index)
            .ok_or_else(|| DecisionError::InvalidDecision("Ability not found".to_string()))?;
        // What the ability means by its granter, until its costs fix the object (rule 201.5a).
        let granter = granter_id
            .filter(|_| crate::granter::names_granter(&ability))
            .map(|id| self.granter_of_source(id));
        let Ability::Activated {
            costs,
            effects,
            is_mana_ability,
            ..
        } = ability.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not an activated ability".to_string(),
            ));
        };
        // A loyalty ability is never a mana ability (rule 605.1a).
        let is_mana_ability =
            is_mana_ability && !costs.iter().any(|c| matches!(c, Cost::Loyalty(_)));
        // Effects that make activated abilities cost more or less change the cost now, and
        // only for this activation (rules 602.1e and 602.4).
        let costs = self.activation_costs(&group, &costs, is_mana_ability);
        let mut changed = ability.clone();
        if let Ability::Activated { costs: own, .. } = &mut changed {
            own.clone_from(&costs);
        }
        let ability = &changed;

        // A sacrifice cost asks which permanent to sacrifice before anything is paid.
        let again = Decision::ActivateAbility {
            group_id,
            ability_index,
            qty: qty.clone(),
            color_choices: color_choices.clone(),
        };
        let asker = self.ability_asker(group.id, &group.state, ability, &[]);
        if self.begin_activation_sacrifice(seat, group_id, &costs, again.clone(), asker)? {
            return Ok(());
        }
        if self.begin_activation_crew(seat, group_id, &costs, again.clone())? {
            return Ok(());
        }
        if self.begin_activation_discard(seat, &costs, again)? {
            return Ok(());
        }

        if !is_mana_ability {
            let mut checkpoint = self.clone();
            checkpoint.cast_checkpoint = None;
            checkpoint.decision_log = Vec::new();
            self.cast_checkpoint = Some(Box::new(checkpoint));

            let pending_act = PendingActivation {
                source_group_id: group_id,
                ability_index,
                qty: qty.clone(),
                ability: ability.clone(),
                source_snapshot: ObjectSnapshot {
                    old_group_id: group_id,
                    state: group.state.clone(),
                    zone: ZoneId::Battlefield,
                    types: None,
                },
                chosen_modes: Vec::new(),
                x_value: None,
                granter,
                copy_link,
            };
            self.pending_cast = Some(PendingCast {
                activation: Some(pending_act),
                ..PendingCast::new(seat, group_id)
            });
            self.advance_cast(seat)?;
            self.decision_log.push(Decision::ActivateAbility {
                group_id,
                ability_index,
                qty,
                color_choices,
            });
            return Ok(());
        }

        // Check the player's color choices before anything is paid or moved.
        if is_mana_ability && let Some(choices) = &color_choices {
            for eff in &effects {
                if let Some((_, mana, _)) = eff.added_mana() {
                    let context = self.ability_context(group_id, &group.state);
                    match mana {
                        ManaProduction::Flexible {
                            amount,
                            options,
                            mode,
                        } => {
                            let total = &self.eval_context_value(amount, &context) * &qty;
                            validate_color_choices(choices, options, &total, *mode)?;
                        }
                        ManaProduction::CommanderColorIdentity { amount, mode } => {
                            let options = self.commander_mana_options(seat);
                            let total = &self.eval_context_value(amount, &context) * &qty;
                            validate_color_choices(choices, &options, &total, *mode)?;
                        }
                        ManaProduction::Circled => {
                            let options = self.circled_colors(group_id);
                            validate_color_choices(choices, &options, &qty, ChoiceMode::Same)?;
                        }
                        ManaProduction::CouldProduce { filter, any_type } => {
                            let options =
                                self.mana_types_could_produce(seat, group_id, filter, *any_type);
                            validate_color_choices(choices, &options, &qty, ChoiceMode::Same)?;
                        }
                        ManaProduction::Fixed(_) | ManaProduction::ChosenColor { .. } => {}
                    }
                }
            }
        }

        // Reject costs referencing undefined qualities before mutating state (rule 903.4f).
        for cost in &costs {
            if let Cost::PayLife(val) = cost
                && self.has_undefined_commander_quality(val, seat)
            {
                return Err(DecisionError::InvalidDecision(
                    "Cost refers to an undefined commander quality".to_string(),
                ));
            }
        }

        // Split off qty. The part that acts comes back to the same place on the battlefield.
        let new_split_id = self.gen_group_id();
        let (mut split_group, place) = self
            .battlefield
            .split_off_in_place(group_id, &qty, new_split_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        let source_state = split_group.state.clone();

        // Pay costs
        let mut sacrificed = false;
        let mut tapped_for_cost = false;
        let mut sacrifices_granter = false;
        let mut sacrifices: Vec<(GroupId, Qty)> = Vec::new();
        for cost in costs.clone() {
            match cost {
                Cost::Tap => {
                    split_group.state.tapped = true;
                    tapped_for_cost = true;
                }
                Cost::SacrificeSelf => {
                    sacrificed = true;
                }
                Cost::SacrificeGranter => {
                    if qty != Qty::ONE || !self.can_sacrifice_granter(seat, granter_id) {
                        return Err(DecisionError::InvalidDecision(
                            "Cannot sacrifice the object that granted the ability".to_string(),
                        ));
                    }
                    sacrifices_granter = true;
                }
                Cost::Sacrifice { filter, count } => {
                    let chosen = self.take_sacrifice_choice(seat, group_id, &filter, &count)?;
                    sacrifices.extend(chosen);
                }
                Cost::PayLife(val) => {
                    if let Some(q) = self.eval_defined_simple_value(&val, seat) {
                        if let Value::Fixed(_) | Value::CommanderColorIdentityCount(_) = val {
                            if self.players[seat].life < q {
                                return Err(DecisionError::InvalidDecision(
                                    "Insufficient life to pay cost".to_string(),
                                ));
                            }
                            self.pay_life(seat, &q);
                        }
                    } else {
                        return Err(DecisionError::InvalidDecision(
                            "Cost refers to an undefined commander quality".to_string(),
                        ));
                    }
                }
                Cost::Mana(mc) => {
                    if !self.players[seat].mana_pool.pay(&mc) {
                        return Err(DecisionError::InvalidDecision(
                            "Cannot pay mana cost".to_string(),
                        ));
                    }
                }
                Cost::Loyalty(_) => {}
                Cost::Crew(power) => {
                    let mut needed = power as i32;
                    let mut to_tap: Vec<(GroupId, Qty)> = Vec::new();
                    for g in &self.battlefield.groups {
                        if needed <= 0 {
                            break;
                        }
                        let chars = self.compute_characteristics(g);
                        if chars.controller == seat && !g.state.tapped {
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
                    for (gid, q) in to_tap {
                        self.modify_battlefield_state(gid, &q, |s| s.tapped = true);
                        self.game_events.push(crate::events::GameEvent {
                            kind: crate::events::GameEventKind::BecomesTapped { object: gid },
                            qty: q,
                        });
                    }
                    self.game_events.push(crate::events::GameEvent {
                        kind: crate::events::GameEventKind::Crew { vehicle: group_id },
                        qty: Qty::ONE,
                    });
                }
                Cost::Untap => {
                    split_group.state.tapped = false;
                }
                Cost::PayPlayerCounters { kind, count } => {
                    self.pay_player_counters_cost(seat, kind, &count)?;
                }
                Cost::DiscardCard(_)
                | Cost::Kicker(_)
                | Cost::Flashback(_)
                | Cost::Morph(_)
                | Cost::Mutate(_)
                | Cost::Megamorph(_)
                | Cost::Disguise(_)
                | Cost::Station
                | Cost::MayExileFromGraveyard { .. }
                | Cost::ExileSelfFromGraveyard
                | Cost::ManaCostOf(_) => {}
            }
        }

        let keep_id = split_group.id;
        let source_now =
            self.battlefield
                .insert_at(place, split_group.state, qty.clone(), false, keep_id);
        // Tapping a permanent for a cost makes it become tapped (rule 603.2e).
        if tapped_for_cost {
            self.game_events.push(crate::events::GameEvent {
                kind: crate::events::GameEventKind::BecomesTapped { object: source_now },
                qty: qty.clone(),
            });
        }
        // A permanent can grant an ability to itself, and then it is the source as it is now.
        let mut granter = match granter {
            Some(g) if g.group == group_id => Some(crate::granter::Granter {
                group: source_now,
                zone: ZoneId::Battlefield,
            }),
            other => self.bind_granter(other, &effects),
        };
        let mark = self.granter_move_mark(granter);
        for (gid, q) in sacrifices {
            self.sacrifice_permanent(gid, &q);
        }
        if sacrifices_granter && let Some(g) = granter {
            self.sacrifice_permanent(g.group, &Qty::ONE);
        }
        if sacrificed {
            self.sacrifice_permanent(source_now, &qty);
        }
        self.follow_granter(&mut granter, mark);

        // If mana ability: resolve immediately
        let mut color_request = None;
        let mut extra_effects = Vec::new();
        let mut mana_context = None;
        if is_mana_ability {
            let mut context = self.ability_context(group_id, &source_state);
            context.granter = granter;
            let pool_before = self.players[seat].mana_pool.total();
            let pool_snapshot = self.players[seat].mana_pool.clone();
            let snow_source = self.is_snow_permanent(&crate::object::Group::new(
                group_id,
                qty.clone(),
                source_state.clone(),
            ));
            for eff in &effects {
                if let Some((_, mana, restriction)) = eff.added_mana() {
                    let chosen = self.ability_chosen(group_id, &source_state);
                    let restriction = restriction.map(|r| r.with_chosen(chosen.as_ref()));
                    let restriction = restriction.as_ref();
                    match mana {
                        ManaProduction::Fixed(cost) => {
                            self.players[seat]
                                .mana_pool
                                .add_cost_times(cost, &qty, restriction);
                        }
                        ManaProduction::ChosenColor { amount } => {
                            // Mana of the color this permanent chose as it entered (rule
                            // 607.2d); with no choice made it makes none (rule 607.5a).
                            if let Some(mtg_ir::ChosenValue::Color { color }) = chosen
                                && let Some(mana_color) = color.to_mana_color()
                            {
                                let total = &self.eval_context_value(amount, &context) * &qty;
                                self.players[seat].mana_pool.add_limited(
                                    mana_color,
                                    &total,
                                    restriction,
                                );
                            }
                        }
                        ManaProduction::Circled => {
                            let options = self.circled_colors(group_id);
                            if let Some(ref choices) = color_choices {
                                for (col, q) in choices {
                                    self.players[seat]
                                        .mana_pool
                                        .add_limited(*col, q, restriction);
                                }
                            } else if let [only] = options.as_slice() {
                                self.players[seat]
                                    .mana_pool
                                    .add_limited(*only, &qty, restriction);
                            } else if !options.is_empty() {
                                color_request = Some(DecisionRequest::ChooseColorChoice {
                                    seat,
                                    options,
                                    amount: qty.clone(),
                                    mode: ChoiceMode::Same,
                                });
                            }
                        }
                        ManaProduction::CouldProduce { filter, any_type } => {
                            let options =
                                self.mana_types_could_produce(seat, group_id, filter, *any_type);
                            if let Some(ref choices) = color_choices {
                                for (col, q) in choices {
                                    self.players[seat]
                                        .mana_pool
                                        .add_limited(*col, q, restriction);
                                }
                            } else if let [only] = options.as_slice() {
                                self.players[seat]
                                    .mana_pool
                                    .add_limited(*only, &qty, restriction);
                            } else if !options.is_empty() {
                                color_request = Some(DecisionRequest::ChooseColorChoice {
                                    seat,
                                    options,
                                    amount: qty.clone(),
                                    mode: ChoiceMode::Same,
                                });
                            }
                        }
                        ManaProduction::Flexible {
                            amount,
                            options,
                            mode,
                        } => {
                            let total = &self.eval_context_value(amount, &context) * &qty;
                            if let Some(ref choices) = color_choices {
                                for (col, q) in choices {
                                    self.players[seat]
                                        .mana_pool
                                        .add_limited(*col, q, restriction);
                                }
                            } else if let [only] = options.as_slice() {
                                self.players[seat].mana_pool.add_limited(
                                    *only,
                                    &total,
                                    restriction,
                                );
                            } else if !options.is_empty() {
                                // Several colors to choose from: ask the player next.
                                color_request = Some(DecisionRequest::ChooseColorChoice {
                                    seat,
                                    options: options.clone(),
                                    amount: total,
                                    mode: *mode,
                                });
                            }
                        }
                        ManaProduction::CommanderColorIdentity { amount, mode } => {
                            let options = self.commander_mana_options(seat);
                            if !options.is_empty() {
                                let total = &self.eval_context_value(amount, &context) * &qty;
                                if let Some(ref choices) = color_choices {
                                    for (col, q) in choices {
                                        self.players[seat].mana_pool.add_limited(
                                            *col,
                                            q,
                                            restriction,
                                        );
                                    }
                                } else if let [only] = options.as_slice() {
                                    self.players[seat].mana_pool.add_limited(
                                        *only,
                                        &total,
                                        restriction,
                                    );
                                } else {
                                    color_request = Some(DecisionRequest::ChooseColorChoice {
                                        seat,
                                        options,
                                        amount: total,
                                        mode: *mode,
                                    });
                                }
                            }
                        }
                    }
                    if color_request.is_some() {
                        self.color_choice_restriction = restriction.cloned();
                    }
                } else {
                    extra_effects.push(eff.clone());
                }
            }
            if !extra_effects.is_empty() {
                mana_context = Some(context);
            }
            if snow_source {
                let added = &self.players[seat].mana_pool.total() - &pool_before;
                self.players[seat].mana_pool.snow += &added;
            }
            // The mana is what the ability added: it goes through replacement effects and tells
            // abilities that look for a permanent tapped for mana (rules 106.12a and 106.12b).
            let (mana, snow) =
                crate::mana_pool::pool_difference(&pool_snapshot, &self.players[seat].mana_pool);
            self.players[seat].mana_pool = pool_snapshot;
            let tap = crate::mana_payment::ManaSourceTap {
                source: source_now,
                tapped: if costs.contains(&Cost::Tap) {
                    qty.clone()
                } else {
                    Qty::ZERO
                },
                snow: snow_source,
            };
            self.produce_mana(seat, &tap, mana, snow);
            if color_request.is_some() {
                self.color_choice_source = Some(tap);
            }
        }

        self.decision_log.push(Decision::ActivateAbility {
            group_id,
            ability_index,
            qty,
            color_choices,
        });
        if is_mana_ability && color_request.is_none() {
            self.resolve_mana_triggers();
            if let Some(mut ctx) = mana_context {
                // Non-mana effects of a mana ability resolve immediately and cannot be undone.
                self.cast_checkpoint = None;
                for eff in &extra_effects {
                    self.execute_effect(eff, seat, &mut ctx);
                }
            }
        } else if is_mana_ability && !extra_effects.is_empty() {
            if let Some(ctx) = mana_context {
                self.cast_checkpoint = None;
                self.pending_mana_effects = Some((seat, ctx, extra_effects));
            }
        }
        self.pending_request = color_request;
        if let Some(prev) = resume_request {
            if self.pending_request.is_some() {
                self.pending_after_color = Some(Box::new(prev));
            } else {
                self.pending_request = Some(prev);
            }
        } else if self.pending_request.is_none()
            && self
                .pending_resolution
                .as_ref()
                .is_some_and(|r| r.context.pending_die_roll.is_some())
        {
            self.resume_die_roll_after_mana();
        }
        // Mana added while paying counts toward the spell.
        if self.pending_request.is_none() && self.pending_cast.is_some() {
            self.continue_payment()?;
        }
        Ok(())
    }

    /// Whether the activation waiting for a choice pays a station cost (rule 702.184a).
    fn activation_taps_for_station(&self, activation: &Decision) -> bool {
        let Decision::ActivateAbility {
            group_id,
            ability_index,
            ..
        } = activation
        else {
            return false;
        };
        self.battlefield.find(*group_id).is_some_and(|group| {
            self.abilities_in_play(group)
                .get(*ability_index)
                .is_some_and(|ab| {
                    matches!(ab, mtg_ir::ability::Ability::Activated { costs, .. }
                    if costs.iter().any(|c| matches!(c, Cost::Station)))
                })
        })
    }

    pub(crate) fn apply_choose_crew(
        &mut self,
        choices: Vec<(crate::object::GroupId, crate::qty::Qty)>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseCrew { power, options, .. }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseCrew".to_string(),
            ));
        };
        let mut total = 0i64;
        for (gid, qty) in &choices {
            let (_, avail, each) =
                options
                    .iter()
                    .find(|(ogid, _, _)| ogid == gid)
                    .ok_or_else(|| {
                        DecisionError::InvalidDecision("Chosen creature cannot crew".to_string())
                    })?;
            if qty > avail || !qty.is_positive() {
                return Err(DecisionError::InvalidDecision(
                    "Crewing with more creatures than there are".to_string(),
                ));
            }
            total = total.saturating_add(
                qty.to_i64()
                    .unwrap_or(i64::MAX)
                    .saturating_mul(*each as i64),
            );
        }
        if total < power as i64 {
            return Err(DecisionError::InvalidDecision(
                "The creatures do not have enough power to crew".to_string(),
            ));
        }
        let Some((activation, prior_request)) = self.pending_activation.take() else {
            return Err(DecisionError::InvalidDecision(
                "No activation is waiting for a crew".to_string(),
            ));
        };
        if self.activation_taps_for_station(&activation)
            && choices
                .iter()
                .fold(Qty::ZERO, |acc, (_, q)| acc + q.clone())
                != Qty::ONE
        {
            // The station cost taps exactly one creature (rule 702.184a).
            self.pending_activation = Some((activation, prior_request));
            return Err(DecisionError::InvalidDecision(
                "Station taps one creature".to_string(),
            ));
        }
        self.activation_crew = Some(choices.clone());
        self.pending_request = Some(prior_request);
        let result = self.submit(activation);
        if result.is_err() {
            self.activation_crew = None;
            return result;
        }
        self.decision_log.push(Decision::ChooseCrew { choices });
        Ok(())
    }
}

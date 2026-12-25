use crate::casting::{CostChoice, CostSacrifices, PaidStatus};
use crate::decision::DecisionError;
use crate::decision::{Decision, DecisionRequest, PriorityAction};
use crate::game::validate_color_choices;
use crate::game::*;
use crate::granter::Granter;
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::Ability;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::mana::ManaColor;
use mtg_ir::mana_production::{ChoiceMode, ManaProduction, ManaRestriction};
use mtg_ir::obj_ref::Value;

struct BattlefieldActivation {
    group_id: GroupId,
    ability_index: usize,
    group: Group,
    ability: Ability,
    costs: Vec<Cost>,
    effects: Vec<Effect>,
    is_mana_ability: bool,
    granter_id: Option<GroupId>,
    granter: Option<Granter>,
    copy_link: Option<u64>,
}

struct PaidActivationSource {
    source_now: GroupId,
    source_state: ObjectState,
    granter: Option<Granter>,
}

struct ManaAbilityOutput {
    color_request: Option<DecisionRequest>,
    mana_context: Option<ResolutionContext>,
    extra_effects: Vec<Effect>,
}

const MOST_EFFECTS_AT_ONCE: u32 = 10_000;

/// How many permanents of a pile can activate the ability in one step. Only a cost that each of
/// them pays with itself is paid that many times. Mana, life, cards and other permanents are paid
/// for one activation, so such an ability is activated one permanent at a time.
pub(crate) fn activations_at_once(
    costs: &[Cost],
    effects: &[Effect],
    is_mana_ability: bool,
    pile: &Qty,
) -> Qty {
    let each_pays_with_itself = costs.iter().all(|cost| match cost {
        Cost::Mana(mana) => mana.is_empty(),
        Cost::Tap | Cost::Untap | Cost::SacrificeSelf | Cost::RemoveCounters { .. } => true,
        _ => false,
    });
    if !each_pays_with_itself {
        return Qty::ONE;
    }
    let most = Qty::from(MOST_EFFECTS_AT_ONCE);
    let has_other_effects = effects.iter().any(|effect| effect.added_mana().is_none());
    if is_mana_ability && has_other_effects && pile > &most {
        return most;
    }
    pile.clone()
}

impl Game {
    pub(crate) fn apply_activate_ability(
        &mut self,
        group_id: crate::object::GroupId,
        ability_index: usize,
        qty: crate::qty::Qty,
        color_choices: Option<Vec<(mtg_ir::mana::ManaColor, crate::qty::Qty)>>,
    ) -> Result<DecisionOutcome, DecisionError> {
        let (seat, resume_request) =
            self.validate_ability_activation_request(group_id, ability_index)?;

        if self.battlefield.find(group_id).is_none() {
            if self.players[seat].graveyard.find(group_id).is_some() {
                return self.begin_zone_activation(
                    seat,
                    group_id,
                    ability_index,
                    ZoneId::Graveyard(seat),
                );
            }
            if self.command.find(group_id).is_some() {
                return self.begin_zone_activation(seat, group_id, ability_index, ZoneId::Command);
            }
            if self.players[seat].hand.find(group_id).is_some() {
                return self.begin_zone_activation(
                    seat,
                    group_id,
                    ability_index,
                    ZoneId::Hand(seat),
                );
            }
        }

        let act = self.prepare_battlefield_activation(group_id, ability_index, &qty)?;
        let again = Decision::ActivateAbility {
            group_id,
            ability_index,
            qty: qty.clone(),
            color_choices: color_choices.clone(),
        };
        if let CostChoice::Asked(req) = self.ask_activation_cost_choices(seat, &act, again)? {
            return Ok(DecisionOutcome::Ask(req));
        }

        if !act.is_mana_ability {
            return self.begin_non_mana_activation(seat, act, qty, color_choices);
        }

        if let Some(choices) = &color_choices {
            self.validate_mana_ability_color_choices(
                seat,
                group_id,
                &act.group.state,
                &act.effects,
                &qty,
                choices,
            )?;
        }
        self.validate_activation_life_costs(seat, &act.costs)?;
        let mana_snap = self
            .activity
            .is_some()
            .then(|| crate::activity::StateFingerprint::capture(self));
        let paid = self.pay_mana_ability_costs(seat, &act, &qty)?;
        let mana_out = self.produce_mana_from_ability(seat, &act, &qty, &paid, &color_choices);
        let color_pending = mana_out.color_request.is_some();

        self.decision_log.push(Decision::ActivateAbility {
            group_id,
            ability_index,
            qty,
            color_choices,
        });
        let res = self.finish_mana_ability(seat, mana_out, resume_request);
        if let Some(snap) = mana_snap
            && !color_pending
        {
            let changed = crate::activity::StateFingerprint::capture(self) != snap;
            self.record_mana_activation(&act.group.state, ability_index, changed);
        }
        res
    }

    fn validate_ability_activation_request(
        &self,
        group_id: GroupId,
        ability_index: usize,
    ) -> Result<(usize, Option<DecisionRequest>), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let matches_action = |actions: &[PriorityAction]| {
            actions.iter().any(|a| {
                matches!(
                    a,
                    PriorityAction::ActivateAbility {
                        group_id: g,
                        ability_index: idx,
                        ..
                    } if *g == group_id && *idx == ability_index
                )
            })
        };
        match req {
            DecisionRequest::Priority { seat, actions, .. } => {
                if !matches_action(actions) {
                    return Err(DecisionError::InvalidDecision(
                        "Cannot activate ability".to_string(),
                    ));
                }
                Ok((*seat, None))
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
                if !matches_action(mana_abilities) {
                    return Err(DecisionError::InvalidDecision(
                        "Cannot activate ability".to_string(),
                    ));
                }
                Ok((*seat, None))
            }
            DecisionRequest::PayUnless { seat, .. } | DecisionRequest::PayWard { seat, .. } => {
                let seat = *seat;
                let mana_abilities = self.mana_ability_actions(seat);
                if !matches_action(&mana_abilities) {
                    return Err(DecisionError::InvalidDecision(
                        "Only mana abilities can be activated now".to_string(),
                    ));
                }
                Ok((seat, Some(req.clone())))
            }
            _ => Err(DecisionError::InvalidDecision(
                "Cannot activate ability now".to_string(),
            )),
        }
    }

    fn prepare_battlefield_activation(
        &self,
        group_id: GroupId,
        ability_index: usize,
        qty: &Qty,
    ) -> Result<BattlefieldActivation, DecisionError> {
        let group = self
            .battlefield
            .find(group_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?
            .clone();
        if &group.qty < qty {
            return Err(DecisionError::InsufficientQuantity);
        }
        if !self.has_card_def(&group.state.kind) {
            return Err(DecisionError::ObjectNotFound(group_id.0));
        }
        let (ability, granter_id, copy_link) = self
            .ability_with_link(&group, ability_index)
            .ok_or_else(|| DecisionError::InvalidDecision("Ability not found".to_string()))?;
        let granter = granter_id
            .filter(|_| crate::granter::needs_granter(&ability))
            .map(|id| self.granter_of_source(id));
        let Ability::Activated {
            costs,
            effects,
            is_mana_ability,
            keyword,
            ..
        } = ability.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not an activated ability".to_string(),
            ));
        };
        if Self::ability_works_only_off_battlefield(&ability) {
            return Err(DecisionError::InvalidDecision(
                "This ability does not work on the battlefield".to_string(),
            ));
        }
        let costs = self.activation_costs(&group, &costs, is_mana_ability, keyword);
        if &activations_at_once(&costs, &effects, is_mana_ability, qty) < qty {
            return Err(DecisionError::InsufficientQuantity);
        }
        let mut changed = ability;
        if let Ability::Activated { costs: own, .. } = &mut changed {
            own.clone_from(&costs);
        }
        Ok(BattlefieldActivation {
            group_id,
            ability_index,
            group,
            ability: changed,
            costs,
            effects,
            is_mana_ability,
            granter_id,
            granter,
            copy_link,
        })
    }

    fn ask_activation_cost_choices(
        &mut self,
        seat: usize,
        act: &BattlefieldActivation,
        again: Decision,
    ) -> Result<CostChoice, DecisionError> {
        let asker = self.ability_asker(act.group.id, &act.group.state, &act.ability, &[]);
        if let CostChoice::Asked(req) = self.begin_activation_sacrifice(
            seat,
            act.group_id,
            &act.costs,
            again.clone(),
            asker.clone(),
        )? {
            return Ok(CostChoice::Asked(req));
        }
        if let CostChoice::Asked(req) =
            self.begin_activation_crew(seat, act.group_id, &act.costs, again.clone())?
        {
            return Ok(CostChoice::Asked(req));
        }
        if let Some(req) = self.begin_activation_keyword_cost(
            seat,
            act.group_id,
            &act.costs,
            again.clone(),
            &asker,
        )? {
            return Ok(CostChoice::Asked(req));
        }
        self.begin_activation_discard(seat, &act.costs, again)
    }

    fn begin_non_mana_activation(
        &mut self,
        seat: usize,
        act: BattlefieldActivation,
        qty: Qty,
        color_choices: Option<Vec<(ManaColor, Qty)>>,
    ) -> Result<DecisionOutcome, DecisionError> {
        self.keep_cast_checkpoint();

        let pending_act = PendingActivation {
            source_group_id: act.group_id,
            ability_index: act.ability_index,
            qty: qty.clone(),
            ability: act.ability,
            source_snapshot: ObjectSnapshot {
                old_group_id: act.group_id,
                state: act.group.state,
                zone: ZoneId::Battlefield,
                types: None,
            },
            chosen_modes: Vec::new(),
            x_value: None,
            granter: act.granter,
            copy_link: act.copy_link,
            joins_attack: None,
            stationed_by: None,
        };
        self.pending_cast = Some(PendingCast {
            activation: Some(pending_act),
            ..PendingCast::new(seat, act.group_id)
        });
        let outcome = self.advance_cast(seat)?;
        self.decision_log.push(Decision::ActivateAbility {
            group_id: act.group_id,
            ability_index: act.ability_index,
            qty,
            color_choices,
        });
        Ok(outcome)
    }

    fn validate_mana_ability_color_choices(
        &self,
        seat: usize,
        group_id: GroupId,
        source_state: &ObjectState,
        effects: &[Effect],
        qty: &Qty,
        choices: &[(ManaColor, Qty)],
    ) -> Result<(), DecisionError> {
        for eff in effects {
            if let Some((_, mana, _)) = eff.added_mana() {
                let context = self.ability_context(group_id, source_state);
                match mana {
                    ManaProduction::Flexible {
                        amount,
                        options,
                        mode,
                    } => {
                        let total = &self.eval_context_value(amount, &context) * qty;
                        let options: Vec<ManaColor> = options.iter().copied().collect();
                        validate_color_choices(choices, &options, &total, *mode)?;
                    }
                    ManaProduction::CommanderColorIdentity { amount, mode } => {
                        let options = self.commander_mana_options(seat);
                        let total = &self.eval_context_value(amount, &context) * qty;
                        validate_color_choices(choices, &options, &total, *mode)?;
                    }
                    ManaProduction::Circled => {
                        let options = self.circled_colors(group_id);
                        validate_color_choices(choices, &options, qty, ChoiceMode::Same)?;
                    }
                    ManaProduction::CouldProduce { filter, any_type } => {
                        let options =
                            self.mana_types_could_produce(seat, group_id, filter, *any_type);
                        validate_color_choices(choices, &options, qty, ChoiceMode::Same)?;
                    }
                    ManaProduction::Fixed(_) | ManaProduction::ChosenColor { .. } => {}
                }
            }
        }
        Ok(())
    }

    fn validate_activation_life_costs(
        &self,
        seat: usize,
        costs: &[Cost],
    ) -> Result<(), DecisionError> {
        for cost in costs {
            if let Cost::PayLife(val) = cost
                && self.has_undefined_commander_quality(val, seat)
            {
                return Err(DecisionError::InvalidDecision(
                    "Cost refers to an undefined commander quality".to_string(),
                ));
            }
        }
        Ok(())
    }

    fn pay_mana_ability_costs(
        &mut self,
        seat: usize,
        act: &BattlefieldActivation,
        qty: &Qty,
    ) -> Result<PaidActivationSource, DecisionError> {
        let mana = self.pay_blight_before_the_source_acts(seat, &act.costs)?;
        self.auto_pay_mana(seat, &mana, &[])?;
        let new_split_id = self.gen_group_id();
        let (mut split_group, place) = self
            .battlefield
            .split_off_in_place(act.group_id, qty, new_split_id)
            .ok_or(DecisionError::ObjectNotFound(act.group_id.0))?;
        let source_state = split_group.state.clone();
        if let Ability::Activated { restrictions, .. } = &act.ability
            && restrictions.contains(&mtg_ir::ActivationRestriction::OncePerTurn)
        {
            *split_group
                .state
                .activations_this_turn
                .entry(act.ability_index)
                .or_insert(0) += 1;
        }
        self.note_only_once(
            &act.ability,
            act.ability_index,
            &mut split_group.state,
            seat,
        );

        let mut sacrificed = false;
        let mut status_paid = PaidStatus::Unchanged;
        let mut sacrifices_granter = false;
        let mut sacrifices: Vec<(GroupId, Qty)> = Vec::new();
        let mut counters_removed = Vec::new();
        let mut tapped = Vec::new();
        for cost in act.costs.clone() {
            match cost {
                Cost::Tap => {
                    split_group.state.tapped = true;
                    status_paid = PaidStatus::Tapped;
                }
                Cost::SacrificeSelf => {
                    sacrificed = true;
                }
                Cost::SacrificeGranter => {
                    if *qty != Qty::ONE || !self.can_sacrifice_granter(seat, act.granter_id) {
                        return Err(DecisionError::InvalidDecision(
                            "Cannot sacrifice the object that granted the ability".to_string(),
                        ));
                    }
                    sacrifices_granter = true;
                }
                Cost::Sacrifice { filter, count } => {
                    let chosen = self.take_sacrifice_choice(seat, act.group_id, &filter, &count)?;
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
                    let accepted = self.accepted_restrictions(seat, None);
                    if self.players[seat]
                        .mana_pool
                        .pay_with_life_for(&mc, &|r| accepted.contains(r))
                        .is_none()
                    {
                        return Err(DecisionError::InvalidDecision(
                            "Cannot pay mana cost".to_string(),
                        ));
                    }
                }
                Cost::Loyalty(_) | Cost::Crew(_) | Cost::Saddle(_) => {}
                Cost::Waterbend(_)
                | Cost::CollectEvidence(_)
                | Cost::Forage
                | Cost::ExileOthersFromGraveyard(_)
                | Cost::Champion { .. }
                | Cost::Teamwork(_)
                | Cost::PromiseGift(_)
                | Cost::ReturnToHand { .. }
                | Cost::HandCard { .. }
                | Cost::Optional { .. } => {
                    let mana = self.pay_activation_keyword_cost(seat, &cost)?;
                    self.auto_pay_mana(seat, &mana, &[])?;
                }
                Cost::TapUntapped { .. } => {
                    tapped = std::mem::take(&mut self.activation_keyword_cost).returns;
                }
                Cost::Untap => {
                    split_group.state.tapped = false;
                    status_paid = PaidStatus::Untapped;
                }
                Cost::ExertSelf => {
                    self.exert(
                        &mut split_group.state,
                        split_group.id,
                        seat,
                        false,
                        Qty::ONE,
                    );
                }
                Cost::PayPlayerCounters { kind, count } => {
                    self.pay_player_counters_cost(seat, kind, &count)?;
                }
                Cost::RemoveCounters { counter, count } => {
                    counters_removed.push(split_group.state.take_counters(counter, &count)?);
                }
                Cost::DiscardCard(count) => {
                    self.pay_discard_cost(seat, &count)?;
                }
                Cost::Mill(n) => self.pay_mill_cost(seat, n)?,
                Cost::Morph(_)
                | Cost::Mutate(_)
                | Cost::Megamorph(_)
                | Cost::Disguise(_)
                | Cost::Station
                | Cost::Blight(_)
                | Cost::Craft { .. }
                | Cost::MayExileFromGraveyard { .. }
                | Cost::Behold { .. }
                | Cost::ExileSelfFromGraveyard
                | Cost::DiscardSelf
                | Cost::RevealSelfFromHand
                | Cost::GenericMana(_)
                | Cost::PerCounter { .. }
                | Cost::ManaCostOf(_) => {}
            }
        }

        let source_now =
            self.return_paying_source(act.group_id, split_group, place, qty, status_paid);
        self.emit_counters_removed(source_now, qty, counters_removed);
        self.tap_for_cost(tapped, act.group_id, source_now);
        let mut granter = match act.granter {
            Some(g) if g.group == act.group_id => Some(Granter {
                group: source_now,
                zone: ZoneId::Battlefield,
            }),
            other => self.pin_granter_if_needed(other, &act.effects),
        };
        self.name_moved_source(&mut sacrifices, act.group_id, source_now);
        self.sacrifice_for_costs(
            &mut granter,
            CostSacrifices {
                others: sacrifices,
                granter: sacrifices_granter,
                source: sacrificed.then_some((source_now, qty)),
            },
        );
        self.emit_keyword_mana_ability(seat, &act.ability, source_now, qty);
        Ok(PaidActivationSource {
            source_now,
            source_state,
            granter,
        })
    }

    fn produce_mana_from_ability(
        &mut self,
        seat: usize,
        act: &BattlefieldActivation,
        qty: &Qty,
        paid: &PaidActivationSource,
        color_choices: &Option<Vec<(ManaColor, Qty)>>,
    ) -> ManaAbilityOutput {
        let mut context = self.ability_context(act.group_id, &paid.source_state);
        context.granter = paid.granter;
        let pool_before = self.players[seat].mana_pool.total();
        let pool_snapshot = self.players[seat].mana_pool.clone();
        let snow_source = self.is_snow_permanent(&Group::new(
            act.group_id,
            qty.clone(),
            paid.source_state.clone(),
        ));
        let mut color_request = None;
        let mut extra_effects = Vec::new();
        let mut mana_context = None;

        for eff in &act.effects {
            if let Some((_, mana, restriction)) = eff.added_mana() {
                let chosen = self.ability_chosen(act.group_id, &paid.source_state);
                let restriction = restriction.map(|r| r.with_chosen(chosen.as_ref()));
                let restriction = restriction.as_ref();
                match mana {
                    ManaProduction::Fixed(cost) => {
                        self.players[seat]
                            .mana_pool
                            .add_cost_times(cost, qty, restriction);
                    }
                    ManaProduction::ChosenColor { amount } => {
                        if let Some(mtg_ir::ChosenValue::Color { color }) = chosen
                            && let Some(mana_color) = color.to_mana_color()
                        {
                            let total = &self.eval_context_value(amount, &context) * qty;
                            self.players[seat].mana_pool.add_limited(
                                mana_color,
                                &total,
                                restriction,
                            );
                        }
                    }
                    ManaProduction::Circled => {
                        let options = self.circled_colors(paid.source_now);
                        self.apply_color_mana_choice(
                            seat,
                            options,
                            qty.clone(),
                            ChoiceMode::Same,
                            color_choices,
                            restriction,
                            &mut color_request,
                        );
                    }
                    ManaProduction::CouldProduce { filter, any_type } => {
                        let options =
                            self.mana_types_could_produce(seat, paid.source_now, filter, *any_type);
                        self.apply_color_mana_choice(
                            seat,
                            options,
                            qty.clone(),
                            ChoiceMode::Same,
                            color_choices,
                            restriction,
                            &mut color_request,
                        );
                    }
                    ManaProduction::Flexible {
                        amount,
                        options,
                        mode,
                    } => {
                        let total = &self.eval_context_value(amount, &context) * qty;
                        self.apply_color_mana_choice(
                            seat,
                            options.iter().copied().collect(),
                            total,
                            *mode,
                            color_choices,
                            restriction,
                            &mut color_request,
                        );
                    }
                    ManaProduction::CommanderColorIdentity { amount, mode } => {
                        let options = self.commander_mana_options(seat);
                        if !options.is_empty() {
                            let total = &self.eval_context_value(amount, &context) * qty;
                            self.apply_color_mana_choice(
                                seat,
                                options,
                                total,
                                *mode,
                                color_choices,
                                restriction,
                                &mut color_request,
                            );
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
            extra_effects = std::iter::repeat_n(extra_effects, qty.to_usize().unwrap_or(1))
                .flatten()
                .collect();
        }
        if snow_source {
            let added = &self.players[seat].mana_pool.total() - &pool_before;
            self.players[seat].mana_pool.snow += &added;
        }
        let (mana, snow) =
            crate::mana_pool::pool_difference(&pool_snapshot, &self.players[seat].mana_pool);
        self.players[seat].mana_pool = pool_snapshot;
        let tap = crate::mana_payment::ManaSourceTap {
            source: paid.source_now,
            tapped: if act.costs.contains(&Cost::Tap) {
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
        ManaAbilityOutput {
            color_request,
            mana_context,
            extra_effects,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_color_mana_choice(
        &mut self,
        seat: usize,
        options: Vec<ManaColor>,
        total: Qty,
        mode: ChoiceMode,
        color_choices: &Option<Vec<(ManaColor, Qty)>>,
        restriction: Option<&ManaRestriction>,
        color_request: &mut Option<DecisionRequest>,
    ) {
        if let Some(choices) = color_choices {
            for (col, q) in choices {
                self.players[seat]
                    .mana_pool
                    .add_limited(*col, q, restriction);
            }
        } else if let [only] = options.as_slice() {
            self.players[seat]
                .mana_pool
                .add_limited(*only, &total, restriction);
        } else if !options.is_empty() {
            *color_request = Some(DecisionRequest::ChooseColorChoice {
                seat,
                options,
                amount: total,
                mode,
            });
        }
    }

    fn finish_mana_ability(
        &mut self,
        seat: usize,
        out: ManaAbilityOutput,
        resume_request: Option<DecisionRequest>,
    ) -> Result<DecisionOutcome, DecisionError> {
        if out.color_request.is_none() {
            self.resolve_mana_triggers();
            if let Some(ctx) = out.mana_context {
                self.finish_mana_effects(seat, ctx, &out.extra_effects);
            }
        } else if !out.extra_effects.is_empty()
            && let Some(ctx) = out.mana_context
        {
            self.pending_mana_effects = Some((seat, ctx, out.extra_effects));
        }
        if let Some(req) = out.color_request {
            if let Some(prev) = resume_request {
                self.pending_after_color = Some(Box::new(prev));
            }
            return Ok(DecisionOutcome::Ask(req));
        }
        if let Some(question) = self.next_color_question() {
            self.pending_after_color = resume_request.map(Box::new);
            return Ok(DecisionOutcome::Ask(question));
        }
        if let Some(prev) = resume_request {
            return Ok(DecisionOutcome::Ask(prev));
        }
        self.pending_request = None;
        if self.has_pending_die_roll() {
            self.resume_die_roll_after_mana();
        }
        if self.pending_request.is_none() && self.pending_cast.is_some() {
            return self.continue_payment();
        }
        Ok(DecisionOutcome::Handled)
    }

    pub(crate) fn finish_mana_effects(
        &mut self,
        seat: usize,
        mut context: crate::resolution::ResolutionContext,
        effects: &[mtg_ir::effect::Effect],
    ) {
        let libraries = |game: &Game| -> Vec<Vec<(GroupId, Qty)>> {
            let libraries = game.players.iter().map(|player| &player.library);
            libraries
                .map(|library| {
                    let cards = library.iter_top_to_bottom();
                    cards.map(|g| (g.id, g.qty.clone())).collect()
                })
                .collect()
        };
        let before = libraries(self);
        for effect in effects {
            self.execute_effect(effect, seat, &mut context);
        }
        if self.cast_checkpoint.is_some() && libraries(self) != before {
            self.library_moved_at = Some(self.decision_log.len());
        }
    }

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
    ) -> Result<DecisionOutcome, DecisionError> {
        let Some(DecisionRequest::ChooseCrew { power, options, .. }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseCrew".to_string(),
            ));
        };
        crate::keywords::crew::check_crew(&choices, &options, power)?;
        let Some((activation, _)) = self.pending_activation.as_ref() else {
            return Err(DecisionError::InvalidDecision(
                "No activation is waiting for a crew".to_string(),
            ));
        };
        if self.activation_taps_for_station(activation)
            && choices
                .iter()
                .fold(Qty::ZERO, |acc, (_, q)| acc + q.clone())
                != Qty::ONE
        {
            return Err(DecisionError::InvalidDecision(
                "Station taps one creature".to_string(),
            ));
        }
        self.activation_crew = Some(choices.clone());
        self.resume_activation(Decision::ChooseCrew { choices })
    }

    pub(crate) fn resume_activation(
        &mut self,
        answer: Decision,
    ) -> Result<DecisionOutcome, DecisionError> {
        let Some((activation, prior_request)) = self.pending_activation.take() else {
            return Err(DecisionError::InvalidDecision(
                "No activation is waiting for a choice".to_string(),
            ));
        };
        self.pending_request = Some(prior_request);
        if let Err(err) = self.submit(activation) {
            self.clear_activation_answers();
            return Err(err);
        }
        self.activation_answers.push(answer);
        if self.pending_activation.is_none() {
            self.decision_log.append(&mut self.activation_answers);
        }
        Ok(DecisionOutcome::Handled)
    }

    pub(crate) fn clear_activation_answers(&mut self) {
        self.activation_sacrifice = None;
        self.activation_crew = None;
        self.activation_keyword_cost = Default::default();
        self.activation_discard = None;
        self.activation_answers.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mtg_ir::Filter;
    use mtg_ir::mana::ManaCost;

    fn at_once(costs: &[Cost]) -> Qty {
        activations_at_once(costs, &[], false, &Qty::from(3u32))
    }

    #[test]
    fn a_pile_pays_together_only_what_each_permanent_pays_with_itself() {
        let one_mana = ManaCost {
            generic: 1,
            ..ManaCost::default()
        };
        assert_eq!(at_once(&[Cost::Tap, Cost::SacrificeSelf]), Qty::from(3u32));
        assert_eq!(at_once(&[Cost::Mana(ManaCost::default())]), Qty::from(3u32));
        for cost in [
            Cost::Mana(one_mana),
            Cost::PayLife(Value::Fixed(Qty::ONE)),
            Cost::DiscardCard(Value::Fixed(Qty::ONE)),
            Cost::Mill(1),
            Cost::Sacrifice {
                filter: Filter::And(Vec::new()),
                count: Value::Fixed(Qty::ONE),
            },
        ] {
            assert_eq!(at_once(&[Cost::Tap, cost]), Qty::ONE);
        }
    }
}

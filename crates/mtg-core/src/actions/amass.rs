use crate::catalog::TokenDef;
use crate::decision::{Decision, DecisionError, DecisionRequest, PermanentPickPurpose};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult, StepResultItem};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::Effect;
use mtg_ir::mana::Color;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub(crate) fn action_amass(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let Effect::Amass { subtype, count } = eff else {
            return;
        };
        let amount = self.eval_amount(count, context);
        let mut armies = self.armies_controlled_by(controller);
        if armies.is_empty() {
            let token_def = TokenDef {
                name: format!("{subtype} Army"),
                card_types: vec![CardType::Creature],
                supertypes: Vec::new(),
                subtypes: vec![subtype.clone(), "Army".to_string()],
                colors: vec![Color::Black],
                power: Some(0),
                toughness: Some(0),
                loyalty: None,
                defense: None,
                keywords: Vec::new(),
                abilities: Vec::new(),
                mana_cost: None,
                enchant: None,
                source: None,
                copy_art: None,
                back: None,
                room: None,
                interchangeable_key: None,
                granter: None,
                is_emblem: false,
            };
            if !self.token_cant_enter(&token_def, controller) {
                self.apply_and_execute_event(PendingEvent::CreateTokens {
                    seat: controller,
                    definition: token_def,
                    back_up: false,
                    qty: Qty::ONE,
                });
            }
            armies = self.armies_controlled_by(controller);
        }
        match armies.as_slice() {
            [] => {}
            [only] => {
                let amassed = self.apply_amass_to(*only, subtype, &amount, controller);
                self.note_step_object(amassed, step_res);
            }
            _ => {
                let asker = self.stack_group_asker(context.source);
                context.pending = Some(PendingResolutionChoice::Amass {
                    subtype: subtype.clone(),
                    count: amount.clone(),
                });
                self.pending_request = Some(DecisionRequest::ChoosePermanent {
                    seat: controller,
                    purpose: PermanentPickPurpose::Amass {
                        subtype: subtype.clone(),
                        count: amount.to_usize().unwrap_or(0) as u32,
                    },
                    options: armies,
                    cancellable: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
            }
        }
    }

    fn armies_controlled_by(&self, controller: usize) -> Vec<GroupId> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| {
                self.effective_controller(g) == controller
                    && self.with_characteristics(g, |c| {
                        c.card_types.contains(&CardType::Creature)
                            && c.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Army"))
                    })
            })
            .map(|g| g.id)
            .collect()
    }

    pub(crate) fn apply_amass_to(
        &mut self,
        gid: GroupId,
        subtype: &str,
        amount: &Qty,
        controller: usize,
    ) -> Option<GroupId> {
        let gid = self.split_and_pin_one(ZoneId::Battlefield, gid)?;
        let (holder, already_has_subtype) = self.battlefield.find(gid).map(|g| {
            (
                self.effective_controller(g),
                self.with_characteristics(g, |c| {
                    c.subtypes.iter().any(|s| s.eq_ignore_ascii_case(subtype))
                }),
            )
        })?;
        if *amount > Qty::ZERO {
            let count = amount * &Qty::from(self.counters_put_factor(holder, CounterKind::P1P1));
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object: gid,
                controller: holder,
                counter: CounterKind::P1P1,
                count,
                qty: Qty::ONE,
            });
        }
        if !already_has_subtype {
            self.apply_effect_to_objects(
                &[gid],
                ContinuousModification::AddSubtype(subtype.to_string()),
                EffectDuration::Indefinite,
                gid,
                controller,
            );
        }
        Some(gid)
    }

    fn note_step_object(&self, object: Option<GroupId>, step_res: &mut StepResult) {
        let Some(group) = object.and_then(|id| self.battlefield.find(id)) else {
            return;
        };
        step_res.objects.push(StepResultItem {
            group_id: group.id,
            qty: group.qty.clone(),
            snapshot: ObjectSnapshot {
                old_group_id: group.id,
                state: group.state.clone(),
                zone: ZoneId::Battlefield,
                types: None,
            },
        });
    }

    pub(crate) fn apply_choose_permanent(&mut self, choice: GroupId) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChoosePermanent {
            options, purpose, ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "No permanent choice is pending".into(),
            ));
        };
        if !options.contains(&choice) {
            return Err(DecisionError::InvalidDecision(
                "That permanent cannot be chosen".into(),
            ));
        }
        if purpose == PermanentPickPurpose::UmbraArmor {
            return self.answer_which_umbra(choice);
        }
        if matches!(purpose, PermanentPickPurpose::Enlist { .. }) {
            return self.answer_enlist(choice);
        }
        let Some(mut res) = self.pending_resolution.take() else {
            return Err(DecisionError::InvalidDecision(
                "No pending resolution for permanent choice".into(),
            ));
        };
        let pending = res.context.pending.take();
        let mut step_res = StepResult::default();
        self.pending_request = None;
        self.decision_log.push(Decision::ChoosePermanent { choice });
        match pending {
            Some(PendingResolutionChoice::Populate { controller }) => {
                self.create_token_copy_of(controller, choice, &res.context, &mut step_res);
            }
            Some(PendingResolutionChoice::Affect(effect)) => {
                res.context.chosen_permanent = self.split_and_pin_one(ZoneId::Battlefield, choice);
                self.execute_effect(&effect, res.controller, &mut res.context);
            }
            Some(PendingResolutionChoice::Exploit) => self.finish_exploit(choice, &res.context),
            Some(PendingResolutionChoice::Encode) => self.finish_encoding(choice, &res.context),
            Some(PendingResolutionChoice::Soulbond { seat }) => {
                self.pair_creatures(res.context.source_permanent(), choice, seat);
            }
            Some(PendingResolutionChoice::Bolster { count }) => {
                self.apply_bolster_to(choice, &count);
            }
            Some(PendingResolutionChoice::Amass { subtype, count }) => {
                let amassed = self.apply_amass_to(choice, &subtype, &count, res.controller);
                self.note_step_object(amassed, &mut step_res);
            }
            Some(PendingResolutionChoice::Explore { explorers }) => {
                self.explore_with(choice, explorers, &mut res.context);
            }
            Some(PendingResolutionChoice::Connive { connivers }) => {
                self.connive_with(choice, connivers, &mut res.context);
            }
            Some(PendingResolutionChoice::RingBearer { seat }) => {
                self.finish_ring_bearer(seat, choice);
            }
            Some(PendingResolutionChoice::Blight { seat, count }) => {
                self.finish_blight(choice, seat, count, &mut res.context);
            }
            Some(PendingResolutionChoice::EmpowerJace { seat, count }) => {
                self.finish_empower_jace(choice, seat, count);
            }
            other => {
                res.context.pending = other;
                self.pending_resolution = Some(res);
                return Err(DecisionError::InvalidDecision(
                    "Unexpected pending permanent choice".into(),
                ));
            }
        }
        res.context.acted_on_late.append(&mut step_res.objects);
        res.context.record_late_objects();
        self.pending_resolution = Some(res);
        if self.pending_request.is_some() {
            return Ok(());
        }
        self.resume_resolution_after_choice();
        Ok(())
    }
}

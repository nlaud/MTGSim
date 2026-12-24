use crate::decision::{Decision, DecisionError, PriorityAction};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{DecisionOutcome, Game, PendingActivation, PendingCast};
use crate::keyword_costs::queued_costs;
use crate::keywords::Source;
use crate::object::{Group, GroupId, ObjectKind, ObjectState, TargetChoice};
use crate::qty::Qty;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::ability::{Ability, ActivationRestriction};
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::{ObjProperty, Value};
use mtg_ir::zone::ZoneKind;
use std::borrow::Cow;

impl Game {
    pub(crate) fn ability_functions_in_zone(ability: &Ability, zone: ZoneKind) -> bool {
        let Ability::Activated {
            costs,
            effects,
            keyword,
            ..
        } = ability
        else {
            return false;
        };
        if *keyword == Some(KeywordId::CommanderNinjutsu) && zone == ZoneKind::Command {
            return true;
        }
        let returns_itself = effects.iter().any(|effect| match effect {
            Effect::ReturnSource { from, .. } => *from == zone,
            Effect::UnearthSource | Effect::TokenOfSource(_) => zone == ZoneKind::Graveyard,
            _ => false,
        });
        returns_itself
            || costs.iter().any(|cost| match cost {
                Cost::ExileSelfFromGraveyard => zone == ZoneKind::Graveyard,
                Cost::DiscardSelf | Cost::RevealSelfFromHand => zone == ZoneKind::Hand,
                _ => false,
            })
    }

    pub(crate) fn ability_works_only_off_battlefield(ability: &Ability) -> bool {
        [ZoneKind::Graveyard, ZoneKind::Hand]
            .into_iter()
            .any(|zone| Self::ability_functions_in_zone(ability, zone))
            && !Self::ability_functions_in_zone(ability, ZoneKind::Battlefield)
    }

    pub(crate) fn card_to_return(
        &self,
        card: GroupId,
        from_hand_or_command: bool,
    ) -> Option<(ZoneId, ObjectState)> {
        let in_players_zone = self.players.iter().enumerate().find_map(|(seat, player)| {
            if from_hand_or_command {
                player.hand.find(card).map(|g| (ZoneId::Hand(seat), g))
            } else {
                player
                    .graveyard
                    .find(card)
                    .map(|g| (ZoneId::Graveyard(seat), g))
            }
        });
        in_players_zone
            .or_else(|| {
                let in_command = self.command.find(card).filter(|_| from_hand_or_command);
                in_command.map(|g| (ZoneId::Command, g))
            })
            .map(|(zone, group)| (zone, group.state.clone()))
    }

    pub(crate) fn command_zone_activation_actions(&self, seat: usize) -> Vec<PriorityAction> {
        self.off_battlefield_activation_actions(seat, ZoneId::Command)
    }

    pub(crate) fn graveyard_activation_actions(&self, seat: usize) -> Vec<PriorityAction> {
        self.off_battlefield_activation_actions(seat, ZoneId::Graveyard(seat))
    }

    pub(crate) fn hand_activation_actions(&self, seat: usize) -> Vec<PriorityAction> {
        self.off_battlefield_activation_actions(seat, ZoneId::Hand(seat))
    }

    fn off_battlefield_activation_actions(&self, seat: usize, zone: ZoneId) -> Vec<PriorityAction> {
        use crate::turn::Step;
        let sorcery_timing = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain)
            && seat == self.active_player
            && self.stack.is_empty();
        let zone_kind = zone.kind();
        let groups: Vec<&Group> = match zone {
            ZoneId::Graveyard(s) => self.players[s].graveyard.iter_top_to_bottom().collect(),
            ZoneId::Hand(s) => self.players[s].hand.groups.iter().collect(),
            ZoneId::Command => self
                .command
                .groups
                .iter()
                .filter(|g| g.state.owner.0 == seat)
                .collect(),
            _ => return Vec::new(),
        };
        let mut actions = Vec::new();
        for run in groups {
            if !matches!(run.state.kind, ObjectKind::Card(_)) {
                continue;
            }
            let abilities = self.abilities_in_zone(run, zone);
            for (index, ability) in abilities.iter().enumerate() {
                let Ability::Activated {
                    costs,
                    effects,
                    restrictions,
                    keyword,
                    ..
                } = ability.as_ref()
                else {
                    continue;
                };
                if abilities[..index].contains(ability)
                    && !restrictions.contains(&ActivationRestriction::OncePerTurn)
                {
                    continue;
                }
                if !Self::ability_functions_in_zone(ability, zone_kind) {
                    continue;
                }
                let card = ObjectSnapshot {
                    old_group_id: run.id,
                    state: run.state.clone(),
                    zone,
                    types: None,
                };
                if self.activation_prohibited_off_battlefield(&card, *keyword) {
                    continue;
                }
                if restrictions.contains(&ActivationRestriction::SorcerySpeed) && !sorcery_timing
                    || restrictions.contains(&ActivationRestriction::YourUpkeep)
                        && !self.is_upkeep_of(seat)
                    || restrictions.contains(&ActivationRestriction::OncePerTurn)
                        && run.state.activations_this_turn.contains_key(&index)
                    || !self.activation_conditions_hold(seat, run.id, restrictions)
                {
                    continue;
                }
                let mut mana = ManaCost::default();
                let mut can_pay = true;
                let costs = self.activation_costs(run, costs, false, *keyword);
                for cost in &costs {
                    match cost {
                        Cost::Mana(mc) => mana = mana.add(mc),
                        Cost::ExileSelfFromGraveyard => {
                            if zone_kind != ZoneKind::Graveyard {
                                can_pay = false;
                            }
                        }
                        Cost::DiscardSelf if zone_kind != ZoneKind::Hand => can_pay = false,
                        Cost::DiscardSelf | Cost::RevealSelfFromHand => {}
                        Cost::Waterbend(_)
                        | Cost::CollectEvidence(_)
                        | Cost::Forage
                        | Cost::ExileOthersFromGraveyard(_)
                        | Cost::Blight(_)
                        | Cost::Optional { .. }
                        | Cost::Sacrifice { .. }
                        | Cost::DiscardCard(_)
                        | Cost::ReturnToHand { .. }
                        | Cost::HandCard { .. }
                        | Cost::TapUntapped { .. }
                        | Cost::PayPlayerCounters { .. }
                        | Cost::PayLife(Value::Fixed(_)) => {
                            if !self.can_pay_ability_keyword_cost(seat, run.id, cost, &costs) {
                                can_pay = false;
                            }
                        }
                        _ => can_pay = false,
                    }
                }
                if !can_pay || !self.can_afford(seat, &mana) {
                    continue;
                }
                let specs: Vec<_> = effects
                    .iter()
                    .flat_map(|eff| eff.targets_for_modes(&[]).into_iter().cloned())
                    .collect();
                if !self.targets_choosable(seat, Some(Source::ability_of(run.id)), &specs) {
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

    pub(crate) fn begin_zone_activation(
        &mut self,
        seat: usize,
        group_id: GroupId,
        ability_index: usize,
        zone: ZoneId,
    ) -> Result<DecisionOutcome, DecisionError> {
        let group = match zone {
            ZoneId::Graveyard(s) => self.players[s].graveyard.find(group_id).cloned(),
            ZoneId::Hand(s) => self.players[s].hand.find(group_id).cloned(),
            ZoneId::Command => self.command.find(group_id).cloned(),
            _ => None,
        }
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        let mut ability = self
            .abilities_in_zone(&group, zone)
            .into_iter()
            .nth(ability_index)
            .map(Cow::into_owned)
            .filter(|a| Self::ability_functions_in_zone(a, zone.kind()))
            .ok_or_else(|| {
                DecisionError::InvalidDecision("Not an activatable ability in this zone".into())
            })?;
        if let Ability::Activated { costs, keyword, .. } = &mut ability {
            *costs = self.activation_costs(&group, costs, false, *keyword);
        }
        let mut checkpoint = self.clone();
        checkpoint.cast_checkpoint = None;
        checkpoint.decision_log = Vec::new();
        self.cast_checkpoint = Some(Box::new(checkpoint));
        if matches!(zone, ZoneId::Hand(_)) {
            self.reveal_object_state(seat, &group.state);
        }
        let types = crate::zone::SnapshotTypes {
            power: self.stat_off_battlefield(&group, ObjProperty::Power),
            toughness: self.stat_off_battlefield(&group, ObjProperty::Toughness),
            ..self.snapshot_types(
                group_id,
                &group.state,
                &self.compute_characteristics(&group),
            )
        };
        let activation = PendingActivation {
            source_group_id: group_id,
            ability_index,
            qty: Qty::ONE,
            ability,
            source_snapshot: ObjectSnapshot {
                old_group_id: group_id,
                state: group.state,
                zone,
                types: Some(types),
            },
            chosen_modes: Vec::new(),
            x_value: None,
            granter: None,
            copy_link: None,
            joins_attack: None,
            stationed_by: None,
        };
        self.pending_cast = Some(PendingCast {
            activation: Some(activation),
            ..PendingCast::new(seat, group_id)
        });
        let outcome = self.advance_cast(seat)?;
        self.decision_log.push(Decision::ActivateAbility {
            group_id,
            ability_index,
            qty: Qty::ONE,
            color_choices: None,
        });
        Ok(outcome)
    }

    fn count_activation_in_hand(&mut self, seat: usize, activation: &PendingActivation) -> GroupId {
        let source = activation.source_group_id;
        let once = matches!(&activation.ability, Ability::Activated { restrictions, .. }
            if restrictions.contains(&ActivationRestriction::OncePerTurn));
        if !once {
            return source;
        }
        let spare = self.gen_group_id();
        self.players[seat]
            .hand
            .modify_state(
                source,
                &Qty::ONE,
                |state| {
                    *state
                        .activations_this_turn
                        .entry(activation.ability_index)
                        .or_insert(0) += 1;
                },
                spare,
            )
            .unwrap_or(source)
    }

    pub(crate) fn stays_revealed_for_forecast(
        &self,
        seat: usize,
        card: &crate::object::Group,
    ) -> bool {
        self.is_upkeep_of(seat)
            && self
                .abilities_in_zone(card, ZoneId::Hand(seat))
                .iter()
                .enumerate()
                .any(|(index, ability)| {
                    matches!(
                        ability.as_ref(),
                        Ability::Activated {
                            keyword: Some(KeywordId::Forecast),
                            ..
                        }
                    ) && card.state.activations_this_turn.contains_key(&index)
                })
    }

    pub(crate) fn finish_zone_activation(
        &mut self,
        seat: usize,
        targets: Vec<TargetChoice>,
    ) -> Result<DecisionOutcome, DecisionError> {
        let Some(pending) = self.pending_cast.as_ref() else {
            return Ok(DecisionOutcome::Clear);
        };
        let Some(activation) = pending.activation.clone() else {
            return Ok(DecisionOutcome::Clear);
        };
        let x = pending
            .x_value
            .as_ref()
            .and_then(|q| q.to_i64())
            .unwrap_or(0)
            .max(0) as u32;
        let Ability::Activated { costs, keyword, .. } = &activation.ability else {
            return Ok(DecisionOutcome::Clear);
        };
        let asker = self.ability_asker(
            activation.source_group_id,
            &activation.source_snapshot.state,
            &activation.ability,
            &pending.chosen_modes,
        );
        let question = self.settle_cast_keyword_cost(
            &queued_costs(costs),
            &crate::keyword_costs::KeywordCostPayer {
                seat,
                source: Some(activation.source_group_id),
                asking: activation.source_group_id,
                spends_source: false,
                other_mana: crate::keyword_costs::mana_part(costs),
                cancellable: true,
                asker: &asker,
            },
        )?;
        if let Some(request) = question {
            if let Some(pending) = self.pending_cast.as_mut() {
                pending.chosen_targets = targets;
                pending.targets_chosen = true;
            }
            return Ok(DecisionOutcome::Ask(request));
        }
        let mut mana = self
            .pending_cast
            .as_ref()
            .and_then(|p| p.keyword_cost.paid.clone())
            .unwrap_or_default();
        for cost in costs {
            match cost {
                Cost::Mana(mc) => mana = mana.add(&mc.apply_x(x)),
                Cost::ExileSelfFromGraveyard => {
                    self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                        under: None,
                        object: activation.source_group_id,
                        from: ZoneId::Graveyard(seat),
                        to: ZoneId::Exile,
                        qty: Qty::ONE,
                    });
                }
                Cost::DiscardSelf => {
                    let landed = self.discard_hand_cards(seat, &[activation.source_group_id]);
                    if let (Some(KeywordId::Cycling), Some(&card)) = (keyword, landed.first()) {
                        self.game_events.push(GameEvent {
                            kind: GameEventKind::Cycle {
                                player: seat,
                                card,
                                x: Qty::from(x),
                            },
                            qty: Qty::ONE,
                        });
                    }
                }
                _ => {}
            }
        }
        let source = self.count_activation_in_hand(seat, &activation);
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.cost = mana;
            if let Some(activation) = pending.activation.as_mut() {
                activation.source_group_id = source;
                activation.x_value = pending.x_value.clone();
                activation.joins_attack = pending.keyword_cost.joins_attack;
            }
            pending.chosen_targets = targets;
            pending.targets_chosen = true;
        }
        self.continue_payment()
    }
}

use crate::decision::{DecisionError, DecisionRequest};
use crate::game::{Game, LogEvent};
use crate::mana_payment::{ManaSource, SourceMana, plan_payment, unpaid_part};
use crate::object::{Group, GroupId, ObjectKind, TargetChoice};
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::{ChoiceMode, ManaProduction};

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
            self.put_spell_on_stack(seat, pending.spell_group_id, pending.chosen_targets)?;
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
        self.log_events.push(LogEvent::CastSpell { seat, card_id });
        Ok(())
    }
}

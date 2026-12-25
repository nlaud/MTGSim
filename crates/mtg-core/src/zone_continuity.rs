use crate::continuous::{ContinuousEffectRecord, EffectFilter, EffectId};
use crate::game::Game;
use crate::object::{GroupId, ObjectState, TargetChoice};
use crate::qty::Qty;
use crate::replacement::ReplacementEffectRecord;
use crate::resolution::ResolutionContext;
use mtg_ir::ability::Ability;
use mtg_ir::continuous::EffectDuration;
use mtg_ir::filter::Filter;
use mtg_ir::replacement::{DamageModification, ReplacementEffect, ReplacementKind};

impl Game {
    pub(crate) fn apply_eff_to_stack_or_battlefield(
        &mut self,
        gid: GroupId,
        qty: &Qty,
        eff_id: EffectId,
        is_control_change: bool,
    ) {
        let changed = self.modify_battlefield_state(gid, qty, |state| {
            state.applied_effects.push(eff_id);
            if is_control_change {
                state.summoning_sick = true;
            }
        });
        if let Some(new_gid) = changed {
            if is_control_change
                && let Some(g) = self.battlefield.groups.iter_mut().find(|g| g.id == new_gid)
            {
                g.pinned = true;
            }
            return;
        }
        if let Some(run) = self.stack.find_mut(gid) {
            run.state.applied_effects.push(eff_id);
            self.bump_characteristics_generation();
        }
    }

    pub(crate) fn get_stack_target_group(
        &self,
        gid: GroupId,
    ) -> Option<(GroupId, Qty, ObjectState)> {
        self.stack
            .find(gid)
            .map(|g| (g.id, Qty::ONE, g.state.clone()))
    }

    pub(crate) fn lock_in_spell_grant(
        &mut self,
        spell: GroupId,
        source: GroupId,
        controller: usize,
        modification: mtg_ir::continuous::ContinuousModification,
    ) {
        const LASTS_AFTER_RESOLUTION_AND_SOURCE_EXIT: EffectDuration = EffectDuration::Indefinite;
        self.lock_in_effect(
            spell,
            source,
            controller,
            modification,
            LASTS_AFTER_RESOLUTION_AND_SOURCE_EXIT,
        );
    }

    pub(crate) fn lock_in_effect(
        &mut self,
        spell: GroupId,
        source: GroupId,
        controller: usize,
        modification: mtg_ir::continuous::ContinuousModification,
        duration: EffectDuration,
    ) {
        let ts = self.gen_timestamp();
        let eff_id = self.gen_effect_id();
        self.continuous_effects.push(ContinuousEffectRecord {
            id: eff_id,
            timestamp: ts,
            source,
            controller,
            duration,
            modification,
            filter: EffectFilter::AppliedObjects,
            condition: None,
        });
        if let Some(run) = self.stack.find_mut(spell) {
            run.state.applied_effects.push(eff_id);
            self.bump_characteristics_generation();
        }
    }

    pub(crate) fn apply_spell_cast_static_grants(&mut self, stack_gid: GroupId) {
        let Some(stack_state) = self.stack.find(stack_gid).map(|r| r.state.clone()) else {
            return;
        };
        let mut grants: Vec<(GroupId, usize, mtg_ir::continuous::ContinuousModification)> =
            Vec::new();
        for g in &self.battlefield.groups {
            let chars = self.compute_characteristics(g);
            let static_ctrl = chars.controller;
            for (ab_idx, ab) in chars.iter_abilities().enumerate() {
                if let Ability::Static(sa) = ab
                    && let Filter::SpellCast(ref inner) = sa.filter
                {
                    if let Some(ref cond) = sa.condition
                        && !self.evaluate_condition_from(
                            cond,
                            static_ctrl,
                            Some(g.id),
                            &crate::events::TriggerContext::default(),
                        )
                    {
                        continue;
                    }
                    if self.state_matches_filter(&stack_state, inner, Some(g.id), static_ctrl) {
                        for modif in &sa.modifications {
                            grants.push((g.id, static_ctrl, modif.clone()));
                        }
                        if !sa.modifications.is_empty() {
                            self.record_static_rule_hit_by_group(g.id, ab_idx);
                        }
                    }
                }
            }
        }
        for (src_gid, static_ctrl, modif) in grants {
            self.lock_in_spell_grant(stack_gid, src_gid, static_ctrl, modif);
        }
    }

    pub(crate) fn transfer_spell_effects_to_permanent(
        &mut self,
        old_stack_gid: GroupId,
        new_bf_gid: GroupId,
    ) {
        for rec in &mut self.replacement_effects {
            if rec.source == old_stack_gid {
                rec.source = new_bf_gid;
            }
        }
        for (_, shield) in &mut self.shield_sources {
            if shield.group == old_stack_gid {
                shield.group = new_bf_gid;
            }
        }
    }

    pub(crate) fn shield_watches(&self, group: GroupId) -> bool {
        let lasts = |id| self.replacement_effects.iter().any(|rec| rec.id == id);
        self.shield_sources
            .iter()
            .any(|(id, shield)| shield.group == group && lasts(*id))
            || self
                .shield_targets
                .iter()
                .any(|(id, target)| *target == group && lasts(*id))
    }

    pub(crate) fn execute_prevent_all_damage_from(
        &mut self,
        duration: EffectDuration,
        controller: usize,
        context: &ResolutionContext,
    ) {
        for t in &context.current_targets {
            let TargetChoice::Object(target_gid) = *t else {
                continue;
            };
            let rep_id = self.gen_replacement_id();
            let src_name = self
                .stack
                .find(target_gid)
                .or_else(|| self.battlefield.find(target_gid))
                .map(|g| self.public_object_name(&g.state))
                .unwrap_or_default();
            self.add_replacement_effect(ReplacementEffectRecord {
                id: rep_id,
                source: target_gid,
                source_name: src_name,
                controller,
                effect: ReplacementEffect {
                    is_self: false,
                    condition: None,
                    kind: ReplacementKind::Damage {
                        source_filter: Some(Filter::SelfRef),
                        target_filter: None,
                        is_combat: None,
                        modification: DamageModification::PreventAll,
                    },
                },
                duration,
                remaining_shield: None,
            });
        }
    }

    pub(crate) fn cast_state(&self, source: Option<GroupId>) -> Option<&ObjectState> {
        source.and_then(|id| {
            self.battlefield
                .find(id)
                .or_else(|| self.stack.find(id))
                .map(|g| &g.state)
                .or_else(|| self.lki.get(id).map(|s| &s.state))
        })
    }

    pub(crate) fn source_times_kicked(
        &self,
        source: Option<GroupId>,
        with: Option<&[mtg_ir::cost::Cost]>,
    ) -> u32 {
        self.cast_state(source).map_or(0, |state| {
            crate::optional_costs::times_kicked(&state.optional_costs_paid, with)
        })
    }

    pub(crate) fn colors_spent_to_cast(&self, source: Option<GroupId>) -> Qty {
        self.cast_state(source).map_or(
            Qty::ZERO,
            |state| Qty::from(state.colors_spent.len() as i64),
        )
    }

    pub(crate) fn spells_cast_this_turn(&self) -> u32 {
        let cast: usize = self.players.iter().map(|p| p.spells_cast_this_turn).sum();
        u32::try_from(cast).unwrap_or(u32::MAX)
    }

    pub(crate) fn spells_cast_before(&self, source: Option<GroupId>) -> Qty {
        self.cast_state(source).map_or(Qty::ZERO, |state| {
            Qty::from(u64::from(state.spells_cast_before))
        })
    }

    pub(crate) fn cast_mark_of(&self, source: Option<GroupId>) -> Option<GroupId> {
        self.cast_state(source).and_then(|state| state.convoke_mark)
    }

    pub(crate) fn source_was_cast_for(
        &self,
        source: Option<GroupId>,
        keyword: mtg_ir::KeywordId,
    ) -> bool {
        self.cast_state(source).is_some_and(|state| {
            state.cast_for == Some(keyword)
                || keyword == mtg_ir::KeywordId::Foretell && state.foretold.is_some()
                || state
                    .optional_costs_paid
                    .iter()
                    .any(|paid| paid.keyword == keyword && paid.times > 0)
        })
    }

    pub(crate) fn source_additional_cost_paid(
        &self,
        source: Option<GroupId>,
        action: Option<mtg_ir::KeywordAction>,
    ) -> bool {
        let paid = self
            .cast_state(source)
            .and_then(|state| state.additional_cost_paid);
        paid.is_some_and(|paid| action.is_none_or(|action| action == paid))
    }

    pub(crate) fn static_times_kicked(
        source: GroupId,
        with: Option<&[mtg_ir::cost::Cost]>,
        battlefield: &[crate::object::Group],
    ) -> u32 {
        battlefield.iter().find(|g| g.id == source).map_or(0, |g| {
            crate::optional_costs::times_kicked(&g.state.optional_costs_paid, with)
        })
    }
}

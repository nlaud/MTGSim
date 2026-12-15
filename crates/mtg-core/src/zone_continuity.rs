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
        let ts = self.gen_timestamp();
        let eff_id = self.gen_effect_id();
        self.continuous_effects.push(ContinuousEffectRecord {
            id: eff_id,
            timestamp: ts,
            source,
            controller,
            duration: LASTS_AFTER_RESOLUTION_AND_SOURCE_EXIT,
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
        self.shield_sources.iter().any(|(id, shield)| {
            shield.group == group && self.replacement_effects.iter().any(|rec| rec.id == *id)
        })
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

    pub(crate) fn source_was_kicked(&self, source: Option<GroupId>) -> bool {
        source.is_some_and(|id| {
            self.battlefield
                .find(id)
                .or_else(|| self.stack.find(id))
                .map(|g| g.state.kicker_paid)
                .or_else(|| self.lki.get(id).map(|s| s.state.kicker_paid))
                .unwrap_or(false)
        })
    }

    pub(crate) fn static_was_kicked(source: GroupId, battlefield: &[crate::object::Group]) -> bool {
        battlefield
            .iter()
            .find(|g| g.id == source)
            .is_some_and(|g| g.state.kicker_paid)
    }
}

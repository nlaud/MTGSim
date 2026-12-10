//! The source permanent becomes a copy of another object (rule 707.4).

use crate::continuous::ContinuousEffectRecord;
use crate::game::Game;
use crate::object::TargetChoice;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    /// The permanent that carries out the ability becomes a copy of the target.
    /// It stays on the battlefield, so nothing enters or leaves and no such ability triggers.
    pub(crate) fn action_become_copy(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::BecomeCopy {
            duration, becomers, ..
        } = eff
        else {
            return;
        };
        let Some(TargetChoice::Object(target)) = context.current_targets.first().cloned() else {
            return;
        };
        let becomer_list: Vec<_> = match becomers {
            Some(filter) => self
                .get_affected_groups(
                    &mtg_ir::effect::Affected::Filtered(filter.clone()),
                    controller,
                    context,
                )
                .into_iter()
                .map(|(gid, _, _)| gid)
                .collect(),
            None => vec![context.source_permanent()],
        };
        for becomer in becomer_list {
            self.become_copy_of(becomer, target, controller, *duration);
        }
    }

    fn become_copy_of(
        &mut self,
        becomer: crate::object::GroupId,
        target: crate::object::GroupId,
        controller: usize,
        duration: mtg_ir::continuous::EffectDuration,
    ) {
        if self.battlefield.find(becomer).is_none() {
            return;
        }
        let Some(copiable) = self.copiable_values_of(target) else {
            return;
        };
        let art = self.art_source_of_object(target);
        let eid = self.gen_effect_id();
        let timestamp = self.gen_timestamp();
        self.continuous_effects.push(ContinuousEffectRecord {
            id: eid,
            timestamp,
            source: becomer,
            controller,
            duration,
            modification: mtg_ir::continuous::ContinuousModification::Copy {
                values: Box::new(copiable),
                exceptions: Vec::new(),
            },
            filter: None,
            condition: None,
        });
        if let Some(art) = art {
            self.copy_art.push((eid, art));
        }
        self.modify_battlefield_state(becomer, &mtg_ir::Qty::ONE, |state| {
            state.applied_effects.push(eid);
        });
        self.bump_characteristics_generation();
    }
}

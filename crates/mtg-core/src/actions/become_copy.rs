use crate::continuous::{ContinuousEffectRecord, EffectFilter};
use crate::game::Game;
use crate::object::TargetChoice;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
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
                .map(|(gid, qty, _)| (gid, qty))
                .collect(),
            None => vec![(context.source_permanent(), mtg_ir::Qty::ONE)],
        };
        for (becomer, qty) in becomer_list {
            self.become_copy_of(becomer, &qty, target, controller, *duration);
        }
    }

    fn become_copy_of(
        &mut self,
        becomer: crate::object::GroupId,
        qty: &mtg_ir::Qty,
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
            filter: EffectFilter::AppliedObjects,
            condition: None,
        });
        if let Some(art) = art {
            self.copy_art.push((eid, art));
        }
        self.modify_battlefield_state(becomer, qty, |state| {
            state.applied_effects.push(eid);
        });
        self.bump_characteristics_generation();
    }
}

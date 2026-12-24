use crate::continuous::{ContinuousEffectRecord, EffectFilter, EffectId};
use crate::game::Game;
use crate::object::GroupId;
use mtg_ir::Ability;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};

impl Game {
    pub(crate) fn apply_effect_to_objects(
        &mut self,
        objects: &[GroupId],
        modification: ContinuousModification,
        duration: EffectDuration,
        source: GroupId,
        controller: usize,
    ) -> Option<EffectId> {
        if objects.is_empty() {
            return None;
        }
        let id = self.gen_effect_id();
        for object in objects {
            if let Some(group) = self.battlefield.find_mut(*object)
                && !group.state.applied_effects.contains(&id)
            {
                group.state.applied_effects.push(id);
            }
        }
        let timestamp = self.gen_timestamp();
        self.continuous_effects.push(ContinuousEffectRecord {
            id,
            timestamp,
            source,
            controller,
            duration,
            modification,
            filter: EffectFilter::AppliedObjects,
            condition: None,
        });
        self.bump_characteristics_generation();
        Some(id)
    }

    pub(crate) fn static_modifications_of(
        &self,
        seat: usize,
    ) -> Vec<(ContinuousModification, usize)> {
        let mut found = Vec::new();
        for group in &self.battlefield.groups {
            if self.effective_controller(group) != seat {
                continue;
            }
            let copies = usize::try_from(group.copies()).unwrap_or(0);
            for ability in &self.abilities_in_play(group) {
                if let Ability::Static(sa) = ability
                    && sa
                        .condition
                        .as_ref()
                        .is_none_or(|condition| self.eval_condition(condition, seat))
                {
                    found.extend(sa.modifications.iter().cloned().map(|m| (m, copies)));
                }
            }
        }
        found
    }
}

use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_regenerate(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Regenerate { target } = eff else {
            return;
        };
        let affected = self.get_affected_groups(target, controller, context);
        for (gid, qty, _) in affected {
            self.modify_battlefield_state(gid, &qty, |state| {
                state.regeneration_shields = state.regeneration_shields.saturating_add(1);
            });
        }
    }

    pub(crate) fn regenerate_group(&mut self, gid: GroupId, qty: &Qty) -> bool {
        let Some(group) = self.battlefield.find(gid) else {
            return false;
        };
        let (target_cant_regen, static_regen) = self.with_characteristics(group, |chars| {
            (chars.cant_be_regenerated, chars.static_regenerate)
        });
        if target_cant_regen || (group.state.regeneration_shields == 0 && !static_regen) {
            return false;
        }
        let has_shield = group.state.regeneration_shields > 0;
        let saved = self.modify_battlefield_state(gid, qty, |state| {
            if has_shield {
                state.regeneration_shields = state.regeneration_shields.saturating_sub(1);
            }
            state.marked_damage = 0;
            state.deathtouch_damage = false;
            state.tapped = true;
        });
        if let Some(saved_id) = saved {
            self.remove_group_from_combat(saved_id);
            return true;
        }
        false
    }
}

use crate::game::Game;
use crate::object::{GroupId, ObjectState};
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::Filter;
use mtg_ir::effect::{Affected, Effect};

impl Game {
    pub(crate) fn action_sacrifice(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Sacrifice {
            target,
            by_its_controller,
        } = eff
        else {
            return;
        };
        let mut affected = match target {
            Affected::Filtered(Filter::SelfRef) => {
                let source = context
                    .source_snapshot
                    .as_ref()
                    .map(|s| s.old_group_id)
                    .unwrap_or(context.source);
                self.battlefield
                    .find(source)
                    .map(|g| vec![(g.id, g.qty.clone(), g.state.clone())])
                    .unwrap_or_default()
            }
            Affected::Filtered(filter) => self
                .battlefield
                .groups
                .iter()
                .filter(|g| {
                    self.effective_controller(g) == controller
                        && self.matches_static_ability_filter(
                            g,
                            filter,
                            context.source_permanent(),
                            controller,
                        )
                })
                .map(|g| (g.id, g.qty.clone(), g.state.clone()))
                .collect(),
            Affected::Target(_) | Affected::Chosen(_) | Affected::Ref(_) | Affected::Players(_) => {
                self.get_affected_groups(target, controller, context)
            }
        };
        affected.retain(|(id, _, _)| {
            self.battlefield.find(*id).is_some_and(|group| {
                *by_its_controller || self.effective_controller(group) == controller
            })
        });
        self.sacrifice_at_once(affected);
    }

    pub(crate) fn sacrifice_at_once(&mut self, leaving: Vec<(GroupId, Qty, ObjectState)>) {
        self.record_leaving_together(&leaving);
        for (id, qty, _) in leaving {
            self.sacrifice_permanent(id, &qty);
        }
        self.release_held_replacements();
    }
}

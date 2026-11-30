//! Sacrifice (rule 701.21).

use crate::game::Game;
use crate::resolution::{ResolutionContext, StepResult};
use crate::zone::ZoneId;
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
        let Effect::Sacrifice { target } = eff else {
            return;
        };
        let affected = match target {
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
                        && self.matches_filter_static(g, filter, controller)
                })
                .map(|g| (g.id, g.qty.clone(), g.state.clone()))
                .collect(),
            Affected::Target(_) | Affected::Ref(_) | Affected::Players(_) => {
                self.get_affected_groups(target, controller, context)
            }
        };
        for (gid, qty, state) in affected {
            self.record_battlefield_lki(gid, state.clone());
            let owner = state.owner.0;
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                object: gid,
                from: ZoneId::Battlefield,
                to: ZoneId::Graveyard(owner),
                qty,
            });
        }
    }
}

//! The linked ability of exile (rule 406.6): it finds the cards the same object exiled.

use crate::game::Game;
use crate::resolution::{ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::zone::ZoneKind;

impl Game {
    pub(crate) fn action_may_cast_exiled(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::MayCastExiled { object } = eff else {
            return;
        };
        let ObjRef::Result(step) = object else {
            return;
        };
        let exiled: Vec<_> = context
            .steps
            .get(*step)
            .map(|res| res.objects.iter().map(|i| i.group_id).collect())
            .unwrap_or_default();
        for old in exiled {
            if let Some((ZoneId::Exile, landed)) = self.lki.moved_to(old)
                && let Some(group) = self.exile.find_mut(landed)
            {
                group.state.may_cast_by = Some(controller);
            }
        }
    }

    pub(crate) fn action_return_exiled_with(
        &mut self,
        eff: &Effect,
        _controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::ReturnExiledWith { to } = eff else {
            return;
        };
        let source = context.source_permanent();
        let linked: Vec<_> = self
            .exile
            .groups
            .iter()
            .filter(|g| g.state.exiled_with == Some(source))
            .map(|g| (g.id, g.qty.clone(), g.state.owner.0))
            .collect();
        for (gid, qty, owner) in linked {
            let destination = match to {
                ZoneKind::Battlefield => ZoneId::Battlefield,
                _ => ZoneId::Hand(owner),
            };
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                object: gid,
                from: ZoneId::Exile,
                to: destination,
                qty,
            });
        }
    }
}

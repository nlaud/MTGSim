//! Flicker: exile permanents, then return the cards to the battlefield (rules 400.7 and 713.8c).

use crate::game::Game;
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_flicker(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let Effect::Flicker {
            target,
            under_your_control,
        } = eff
        else {
            return;
        };
        let under = under_your_control.then_some(controller);
        let aff = self.get_affected_groups(target, controller, context);
        for (gid, qty, state) in aff {
            // The new object a melded or merged permanent becomes is each of its cards (rules
            // 713.8c and 731.3c). Each is found by what the move itself added to exile, so an
            // identical card that was already there stays there.
            let before: Vec<(GroupId, Qty)> = self
                .exile
                .groups
                .iter()
                .map(|g| (g.id, g.qty.clone()))
                .collect();
            self.record_battlefield_lki(gid, state);
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                object: gid,
                from: ZoneId::Battlefield,
                to: ZoneId::Exile,
                qty,
            });
            let arrived: Vec<(GroupId, Qty)> = self
                .exile
                .groups
                .iter()
                .filter(|g| matches!(g.state.kind, ObjectKind::Card(_)))
                .filter_map(|g| {
                    let had = before.iter().find(|(id, _)| *id == g.id);
                    let added = match had {
                        Some((_, had)) => &g.qty - had,
                        None => g.qty.clone(),
                    };
                    (!added.is_zero()).then_some((g.id, added))
                })
                .collect();
            // A merged permanent comes back once the order of its cards is chosen
            // (rule 731.3b).
            let waiting = self.pending_arrangements.iter_mut().find(|job| {
                job.zone == ZoneId::Exile
                    && job
                        .remaining
                        .iter()
                        .any(|(id, _)| arrived.iter().any(|(a, _)| a == id))
            });
            if let Some(job) = waiting {
                job.then_return = true;
                job.return_under = under;
                continue;
            }
            for (id, qty) in arrived {
                self.return_from_exile(id, qty, under);
            }
        }
    }

    /// Returns the ordered cards of a flickered merged permanent, the oldest first, so they
    /// keep that order on the battlefield (rule 731.3b).
    pub(crate) fn return_flickered(&mut self, ids: &[GroupId], under: Option<usize>) {
        for id in ids {
            self.return_from_exile(*id, Qty::ONE, under);
        }
    }

    /// Returns a card under its owner's control, or under that of the player `under` names.
    fn return_from_exile(&mut self, id: GroupId, qty: Qty, under: Option<usize>) {
        self.entering_controller = under;
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            object: id,
            from: ZoneId::Exile,
            to: ZoneId::Battlefield,
            qty,
        });
        self.entering_controller = None;
    }
}

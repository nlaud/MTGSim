//! Exile (rule 701.13).

use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult, StepResultItem};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::ObjRef;

impl Game {
    pub(crate) fn action_exile(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let (target, until, face_down) = match eff {
            Effect::Exile { target, until } => (target, until.as_ref(), false),
            Effect::ExileFaceDown { target } => (target, None, true),
            _ => return,
        };
        // Rules 610.3a and 610.3b: if the event the exile waits for already happened, the
        // object is not exiled at all.
        if until.is_some() {
            if self.battlefield.find(context.source_permanent()).is_none() {
                return;
            }
            // The holder is pinned so that it stays one object when identical permanents
            // merge into one group.
            let holder = context.source_permanent();
            self.exile_hold = self.pin(ZoneId::Battlefield, holder).or(Some(holder));
        }
        let followed = matches!(target, Affected::Ref(ObjRef::Triggering))
            && self.exile_triggering_object_from_its_new_zone(context, step_res);
        let affected = if followed {
            Vec::new()
        } else {
            self.get_affected_groups(target, controller, context)
        };
        let pile_id = face_down.then(|| self.gen_group_id().0);
        for (gid, qty, state) in affected {
            self.record_battlefield_lki(gid, state.clone());
            let snapshot = ObjectSnapshot {
                old_group_id: gid,
                state: state.clone(),
                zone: ZoneId::Battlefield,
                types: self.types_in_play(gid),
            };
            step_res.objects.push(StepResultItem {
                group_id: gid,
                qty: qty.clone(),
                snapshot,
            });

            // The same zone change as any other move (rule 400.7): replacement effects
            // apply, leaves-the-battlefield triggers see it, and the card is front face
            // up in exile.
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                object: gid,
                from: ZoneId::Battlefield,
                to: ZoneId::Exile,
                qty: qty.clone(),
            });
            self.mark_exiled(gid, &qty, face_down, pile_id, context);
        }
        self.exile_hold = None;
    }

    /// Returns the cards that an "exile until ~ leaves the battlefield" effect holds, once
    /// the permanent that held them is gone. They return under their owner's control, all at
    /// once (rules 610.3, 610.3c, 610.3d).
    pub(crate) fn release_held_exiles(&mut self) {
        let released: Vec<_> = self
            .exile
            .groups
            .iter()
            .filter(|g| {
                g.state
                    .held_by
                    .is_some_and(|holder| self.battlefield.find(holder).is_none())
            })
            .map(|g| (g.id, g.qty.clone()))
            .collect();
        for (object, qty) in released {
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                object,
                from: ZoneId::Exile,
                to: ZoneId::Battlefield,
                qty,
            });
        }
    }

    /// Marks the card that an exile effect just put in the exile zone: face down when the
    /// effect says so (rule 406.3), and linked to the permanent whose ability exiled it
    /// (rule 406.6).
    fn mark_exiled(
        &mut self,
        old: GroupId,
        qty: &Qty,
        face_down: bool,
        exile_pile: Option<u64>,
        context: &ResolutionContext,
    ) {
        let link = self.new_exile_link(context);
        if !face_down && link.is_none() {
            return;
        }
        let Some((ZoneId::Exile, landed)) = self.lki.moved_to(old) else {
            return;
        };
        if let Some(placed) = self.mark_exile_group(landed, qty, face_down, link, exile_pile) {
            self.lki.record_move(old, ZoneId::Exile, placed);
        }
    }

    /// Puts a card owned by `owner` from exile into its owner's graveyard (rule 406.4).
    /// Face-down exiled cards the controller cannot look at are grouped by pile, so the
    /// controller picks a card or pile and one card is chosen at random from that pile.
    pub(crate) fn action_put_exiled_to_graveyard(
        &mut self,
        owner_filter: &mtg_ir::trigger::PlayerFilter,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        use crate::piles::{PileCard, PilePurpose};
        use std::collections::BTreeMap;
        type HiddenExileGroups = BTreeMap<(usize, Option<u64>), Vec<(GroupId, usize)>>;

        let mut piles: Vec<Vec<GroupId>> = Vec::new();
        let mut shown: Vec<Vec<PileCard>> = Vec::new();
        let mut hidden_piles: HiddenExileGroups = BTreeMap::new();

        for g in &self.exile.groups {
            if !matches!(g.state.kind, crate::object::ObjectKind::Card(_))
                || !self.matches_player_filter(owner_filter, controller, g.state.owner.0)
            {
                continue;
            }
            let visible = !g.state.face_down
                || g.state.face_down_viewer == Some(crate::object::PlayerId(controller));
            if visible {
                piles.push(vec![g.id]);
                shown.push(vec![self.pile_card(&g.state)]);
            } else {
                let count = g.qty.to_usize().unwrap_or(1).max(1);
                hidden_piles
                    .entry((g.state.owner.0, g.state.exile_pile))
                    .or_default()
                    .push((g.id, count));
            }
        }
        for ((_, _), groups) in hidden_piles {
            let total: usize = groups.iter().map(|(_, n)| *n).sum();
            piles.push(groups.into_iter().map(|(id, _)| id).collect());
            let hidden = PileCard {
                name: "Face-down card".to_string(),
                card_id: None,
            };
            shown.push(vec![hidden; total]);
        }

        if piles.is_empty() {
            return;
        }
        if piles.len() == 1 {
            self.put_random_exiled_from_pile(&piles[0]);
            return;
        }
        context.pending_exile_piles = piles;
        self.pending_request = Some(crate::decision::DecisionRequest::ChoosePile {
            seat: controller,
            piles: shown,
            purpose: PilePurpose::ExileToGraveyard,
        });
    }

    pub(crate) fn put_random_exiled_from_pile(&mut self, pile_groups: &[GroupId]) {
        let mut candidates = Vec::new();
        for &gid in pile_groups {
            if let Some(g) = self.exile.find(gid) {
                let count = g.qty.to_usize().unwrap_or(1).max(1);
                for _ in 0..count {
                    candidates.push((gid, g.state.owner.0));
                }
            }
        }
        if candidates.is_empty() {
            return;
        }
        let idx = if candidates.len() == 1 {
            0
        } else {
            self.rng.next_roll(candidates.len() as u64) as usize
        };
        let (object, owner) = candidates[idx];
        self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
            object,
            from: ZoneId::Exile,
            to: ZoneId::Graveyard(owner),
            qty: Qty::ONE,
        });
    }
}

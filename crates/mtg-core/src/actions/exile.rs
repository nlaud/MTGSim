use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult, StepResultItem};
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
        if until.is_some() {
            if self.battlefield.find(context.source_permanent()).is_none() {
                return;
            }
            let holder = context.source_permanent();
            self.exile_hold = self
                .split_and_pin_one(ZoneId::Battlefield, holder)
                .or(Some(holder));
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
            let from = self.zone_of(gid).unwrap_or(ZoneId::Battlefield);
            if from == ZoneId::Battlefield {
                self.record_battlefield_lki(gid, state.clone());
            }
            let snapshot = ObjectSnapshot {
                old_group_id: gid,
                state: state.clone(),
                zone: from,
                types: self.types_in_play(gid),
            };
            step_res.objects.push(StepResultItem {
                group_id: gid,
                qty: qty.clone(),
                snapshot,
            });

            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                under: None,
                object: gid,
                from,
                to: ZoneId::Exile,
                qty: qty.clone(),
            });
            self.mark_exiled(gid, &qty, face_down, pile_id, context);
        }
        self.exile_hold = None;
    }

    pub(crate) fn release_held_exiles(&mut self) {
        let released: Vec<_> = self
            .exile
            .groups
            .iter()
            .filter(|g| {
                g.state
                    .held_by
                    .is_some_and(|holder| !self.still_on_battlefield(holder))
            })
            .map(|g| (g.id, g.qty.clone()))
            .collect();
        for (object, qty) in released {
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                under: None,
                object,
                from: ZoneId::Exile,
                to: ZoneId::Battlefield,
                qty,
            });
        }
    }

    pub(crate) fn mark_exiled(
        &mut self,
        old: GroupId,
        qty: &Qty,
        face_down: bool,
        exile_pile: Option<u64>,
        context: &ResolutionContext,
    ) {
        let link = self.pin_exile_link(context);
        if !face_down && link.is_none() {
            return;
        }
        let Some((ZoneId::Exile, landed)) = self.lki.moved_to(old) else {
            return;
        };
        if let Some(placed) = self.mark_exile_group(landed, qty, face_down, link, exile_pile) {
            self.lki.record_move(old, ZoneId::Exile, placed);
        }
        self.mark_other_parts(old, face_down, link, exile_pile);
    }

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
                || g.state
                    .face_down_viewers
                    .contains(&crate::object::PlayerId(controller));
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
        context.pending = Some(PendingResolutionChoice::ExilePiles(piles));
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
            self.rng.next_bounded(candidates.len() as u64) as usize
        };
        let (object, owner) = candidates[idx];
        self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
            under: None,
            object,
            from: ZoneId::Exile,
            to: ZoneId::Graveyard(owner),
            qty: Qty::ONE,
        });
    }
}

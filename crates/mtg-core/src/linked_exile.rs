use crate::decision::{Decision, DecisionError, DecisionRequest, GraveyardCardsPurpose};
use crate::game::Game;
use crate::object::{ExileLink, GroupId, ObjectKind};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::Filter;
use mtg_ir::obj_ref::ObjProperty;

impl Game {
    pub(crate) fn exile_link_of(&self, context: &ResolutionContext) -> Option<ExileLink> {
        let source = context.source_permanent();
        let permanent = self.battlefield.find(source).is_some()
            || context
                .source_snapshot
                .as_ref()
                .is_some_and(|s| s.zone == ZoneId::Battlefield);
        permanent.then(|| ExileLink {
            source,
            // A permanent that grants an ability to itself counts as having it printed on it
            // (rule 607.1a). Abilities of another grant are linked only to each other
            // (rule 607.5).
            grant: context.granter.map(|g| g.group).filter(|g| *g != source),
            copy: context.copy_link,
        })
    }

    pub(crate) fn pin_exile_link(&mut self, context: &ResolutionContext) -> Option<ExileLink> {
        let mut link = self.exile_link_of(context)?;
        if let Some(pinned) = self.split_and_pin_one(ZoneId::Battlefield, link.source) {
            link.source = pinned;
        }
        Some(link)
    }

    pub(crate) fn mark_exile_group(
        &mut self,
        exiled: GroupId,
        qty: &Qty,
        face_down: bool,
        link: Option<ExileLink>,
        exile_pile: Option<u64>,
    ) -> Option<GroupId> {
        let split_id = self.gen_group_id();
        let mut group = self.exile.split_off(exiled, qty, split_id)?;
        group.state.face_down = face_down;
        group.state.exiled_with = link;
        group.state.exile_pile = exile_pile;
        let id = group.id;
        self.bump_characteristics_generation();
        Some(
            self.exile
                .insert(group.state, group.qty, crate::zone::PilePin::Pinned, id),
        )
    }

    pub(crate) fn linked_exiled(&self, link: ExileLink) -> Vec<(GroupId, Qty, usize)> {
        self.exile
            .groups
            .iter()
            .filter(|g| g.state.exiled_with == Some(link))
            .map(|g| (g.id, g.qty.clone(), g.state.owner.0))
            .collect()
    }

    pub(crate) fn linked_exiled_property(
        &self,
        context: &ResolutionContext,
        prop: ObjProperty,
    ) -> Qty {
        let Some(link) = self.exile_link_of(context) else {
            return Qty::ZERO;
        };
        let sum: i64 = self
            .exile
            .groups
            .iter()
            .filter(|g| g.state.exiled_with == Some(link))
            .map(|g| {
                let each = self.get_object_property(&g.state, prop.clone());
                each.saturating_mul(g.qty.to_i64().unwrap_or(1))
            })
            .sum();
        Qty::from(sum)
    }

    pub(crate) fn link_replaced_exile(&mut self, old: GroupId, qty: &Qty, landed: GroupId) {
        let Some(at) = self.replacement_exiles.iter().position(|(o, _)| *o == old) else {
            return;
        };
        let (_, link) = self.replacement_exiles.remove(at);
        if let Some(placed) = self.mark_exile_group(landed, qty, false, Some(link), None) {
            self.lki.record_move(old, ZoneId::Exile, placed);
        }
        self.mark_other_parts(old, false, Some(link), None);
    }

    pub(crate) fn mark_other_parts(
        &mut self,
        old: GroupId,
        face_down: bool,
        link: Option<ExileLink>,
        exile_pile: Option<u64>,
    ) {
        for (zone, part) in self.lki.other_parts_of(old) {
            if zone == ZoneId::Exile
                && let Some(placed) =
                    self.mark_exile_group(part, &Qty::ONE, face_down, link, exile_pile)
            {
                self.lki.rename_moved(ZoneId::Exile, part, placed);
            }
        }
    }

    pub(crate) fn exile_cost_options(
        &self,
        seat: usize,
        spell: GroupId,
        filter: &Filter,
    ) -> Vec<GroupId> {
        self.players[seat]
            .graveyard
            .iter_top_to_bottom()
            .filter(|g| {
                g.id != spell
                    && matches!(g.state.kind, ObjectKind::Card(_))
                    && self.state_matches_filter(&g.state, filter, Some(spell), seat)
            })
            .map(|g| g.id)
            .collect()
    }

    pub(crate) fn apply_exile_cost(
        &mut self,
        choices: Vec<GroupId>,
    ) -> Result<crate::game::DecisionOutcome, DecisionError> {
        let wrong = |why: &str| DecisionError::InvalidDecision(why.to_string());
        let Some(DecisionRequest::ChooseGraveyardCards {
            seat,
            options,
            max,
            min_cards,
            purpose,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(wrong("No choice of cards is pending"));
        };
        if max.is_some_and(|max| choices.len() > max as usize) {
            return Err(wrong("Too many cards"));
        }
        if choices.len() < min_cards as usize {
            return Err(wrong("Too few cards"));
        }
        for id in &choices {
            let have = self.players[seat]
                .graveyard
                .find(*id)
                .and_then(|g| g.qty.to_usize())
                .unwrap_or(0);
            let wanted = choices.iter().filter(|c| *c == id).count();
            if !options.contains(id) || wanted > have {
                return Err(wrong("That card cannot be chosen"));
            }
        }
        if let Some(pending) = self.pending_cast.as_mut() {
            let paid = Some(choices.clone());
            match purpose {
                GraveyardCardsPurpose::Delve => pending.delved = paid,
                _ => pending.exile_cost = paid,
            }
        }
        let outcome = self.advance_cast(seat)?;
        self.decision_log
            .push(Decision::ChooseGraveyardCards { choices });
        Ok(outcome)
    }

    pub(crate) fn pay_exile_cost(&mut self, seat: usize, spell: GroupId, cards: &[GroupId]) {
        for id in cards {
            let link = ExileLink {
                source: spell,
                grant: None,
                copy: None,
            };
            self.replacement_exiles.push((*id, link));
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                under: None,
                object: *id,
                from: ZoneId::Graveyard(seat),
                to: ZoneId::Exile,
                qty: Qty::ONE,
            });
        }
    }

    pub(crate) fn follow_exile_link(&mut self, spell: GroupId, permanent: GroupId) {
        let linked = self.linked_exiled(ExileLink {
            source: spell,
            grant: None,
            copy: None,
        });
        if linked.is_empty() {
            return;
        }
        let source = self
            .split_and_pin_one(ZoneId::Battlefield, permanent)
            .unwrap_or(permanent);
        for (id, _, _) in linked {
            if let Some(group) = self.exile.find_mut(id) {
                group.state.exiled_with = Some(ExileLink {
                    source,
                    grant: None,
                    copy: None,
                });
            }
        }
    }

    pub(crate) fn link_exiled_to_token(
        &mut self,
        context: &ResolutionContext,
        token: GroupId,
        grant: Option<GroupId>,
    ) {
        let exiled: Vec<(GroupId, Qty)> = context
            .steps
            .iter()
            .flat_map(|step| &step.objects)
            .filter_map(|item| {
                let id = match self.lki.moved_to(item.group_id) {
                    Some((ZoneId::Exile, landed)) => landed,
                    _ => item.group_id,
                };
                self.exile.find(id).map(|_| (id, item.qty.clone()))
            })
            .collect();
        if exiled.is_empty() {
            return;
        }
        let source = self
            .split_and_pin_one(ZoneId::Battlefield, token)
            .unwrap_or(token);
        for (id, qty) in exiled {
            let (face_down, pile) = self
                .exile
                .find(id)
                .map(|g| (g.state.face_down, g.state.exile_pile))
                .unwrap_or((false, None));
            self.mark_exile_group(
                id,
                &qty,
                face_down,
                Some(ExileLink {
                    source,
                    grant,
                    copy: None,
                }),
                pile,
            );
        }
    }
}

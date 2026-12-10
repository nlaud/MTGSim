//! Which cards in exile a pair of linked abilities shares (rules 406.6 and 607).

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::object::{ExileLink, GroupId, ObjectKind};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::Filter;
use mtg_ir::obj_ref::ObjProperty;

impl Game {
    /// The link of the ability being carried out: the permanent it belongs to, and the object
    /// that granted it when it is not printed there. A spell has none.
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
            // A copied pair of linked abilities is linked only to itself (rule 707.7).
            copy: context.copy_link,
        })
    }

    /// The link to record on cards this ability exiles now. The source gets a group of its
    /// own, so that it stays the one object when identical permanents share a pile.
    pub(crate) fn new_exile_link(&mut self, context: &ResolutionContext) -> Option<ExileLink> {
        let mut link = self.exile_link_of(context)?;
        if let Some(pinned) = self.pin(ZoneId::Battlefield, link.source) {
            link.source = pinned;
        }
        Some(link)
    }

    /// Marks `qty` cards of an exile group as face down or not, and as linked. The marked
    /// cards sit in a group of their own, whose id is returned.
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
        Some(self.exile.insert(group.state, group.qty, true, id))
    }

    /// The cards in exile that the linked ability finds, with their number and owner.
    pub(crate) fn linked_exiled(&self, link: ExileLink) -> Vec<(GroupId, Qty, usize)> {
        self.exile
            .groups
            .iter()
            .filter(|g| g.state.exiled_with == Some(link))
            .map(|g| (g.id, g.qty.clone(), g.state.owner.0))
            .collect()
    }

    /// A characteristic of "the exiled card". Several cards give the sum of their answers
    /// (rule 607.3).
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

    /// Links cards that a replacement effect of a permanent just exiled (rule 607.2b).
    pub(crate) fn link_replaced_exile(&mut self, old: GroupId, qty: &Qty, landed: GroupId) {
        let Some(at) = self.replacement_exiles.iter().position(|(o, _)| *o == old) else {
            return;
        };
        let (_, link) = self.replacement_exiles.remove(at);
        if let Some(placed) = self.mark_exile_group(landed, qty, false, Some(link), None) {
            self.lki.record_move(old, ZoneId::Exile, placed);
        }
    }

    /// The cards of the seat's graveyard that a spell lets it exile as a cost.
    pub(crate) fn exile_cost_options(
        &self,
        seat: usize,
        spell: GroupId,
        filter: &Filter,
    ) -> Vec<GroupId> {
        self.players[seat]
            .graveyard
            .runs
            .iter()
            .filter(|g| {
                g.id != spell
                    && matches!(g.state.kind, ObjectKind::Card(_))
                    && self.state_matches_filter(&g.state, filter, seat)
            })
            .map(|g| g.id)
            .collect()
    }

    /// Records the cards chosen to be exiled as a cost of the spell being cast.
    pub(crate) fn apply_exile_cost(&mut self, choices: Vec<GroupId>) -> Result<(), DecisionError> {
        let wrong = |why: &str| DecisionError::InvalidDecision(why.to_string());
        let Some(DecisionRequest::ChooseGraveyardCards {
            seat, options, max, ..
        }) = self.pending_request.clone()
        else {
            return Err(wrong("No choice of cards is pending"));
        };
        if max.is_some_and(|max| choices.len() > max as usize) {
            return Err(wrong("Too many cards"));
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
            pending.exile_cost = Some(choices.clone());
        }
        self.pending_request = None;
        self.advance_cast(seat)?;
        self.decision_log
            .push(Decision::ChooseGraveyardCards { choices });
        Ok(())
    }

    /// Pays the exile part of a spell's cost and links the cards to the spell (rule 607.2q).
    pub(crate) fn pay_exile_cost(&mut self, seat: usize, spell: GroupId, cards: &[GroupId]) {
        for id in cards {
            let link = ExileLink {
                source: spell,
                grant: None,
                copy: None,
            };
            self.replacement_exiles.push((*id, link));
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                object: *id,
                from: ZoneId::Graveyard(seat),
                to: ZoneId::Exile,
                qty: Qty::ONE,
            });
        }
    }

    /// The permanent a spell became is linked to what its costs exiled (rule 607.2q).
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
            .pin(ZoneId::Battlefield, permanent)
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

    /// Links the cards that the resolving ability exiled to a token it creates with an ability
    /// that refers to them (rule 607.1d).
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
        let source = self.pin(ZoneId::Battlefield, token).unwrap_or(token);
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

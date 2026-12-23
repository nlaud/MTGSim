use crate::decision::{DecisionRequest, HandCardsPurpose};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;

impl Game {
    pub(crate) fn ask_aura_swap(&mut self, controller: usize, context: &ResolutionContext) {
        let aura = context.source_permanent();
        let options = self.auras_to_swap_in(controller, aura);
        if options.is_empty() {
            return;
        }
        let asker = self.stack_group_asker(context.source);
        self.pending_request = Some(DecisionRequest::ChooseHandCards {
            seat: controller,
            object: aura,
            options,
            min: 0,
            max: Some(1),
            purpose: HandCardsPurpose::AuraSwap,
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    fn auras_to_swap_in(&self, seat: usize, aura: GroupId) -> Vec<GroupId> {
        let Some(old) = self.battlefield.find(aura).filter(|group| {
            matches!(group.state.kind, ObjectKind::Card(_)) && group.state.owner.0 == seat
        }) else {
            return Vec::new();
        };
        self.players[seat]
            .hand
            .groups
            .iter()
            .filter(|card| self.could_replace_aura(card, old))
            .map(|card| card.id)
            .collect()
    }

    fn could_replace_aura(&self, card: &Group, old: &Group) -> bool {
        if let Some(player) = old.state.attached_to_player {
            return self.can_enchant_player(card, player);
        }
        let seat = card.state.owner.0;
        old.state
            .attached_to
            .and_then(|host| self.battlefield.find(host))
            .is_some_and(|host| {
                self.enchant_filter_of(card)
                    .is_some_and(|filter| self.matches_filter_static(host, &filter, seat))
                    && !self.permanent_protected_from(host, card.id)
            })
    }

    pub(crate) fn finish_aura_swap(&mut self, seat: usize, aura: GroupId, choices: &[GroupId]) {
        let (Some(&card), Some(old)) = (choices.first(), self.battlefield.find(aura)) else {
            return;
        };
        let state = old.state.clone();
        let (host, player) = (state.attached_to, state.attached_to_player);
        self.record_battlefield_lki(aura, state);
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: aura,
            from: ZoneId::Battlefield,
            to: ZoneId::Hand(seat),
            qty: Qty::ONE,
        });
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: card,
            from: ZoneId::Hand(seat),
            to: ZoneId::Battlefield,
            qty: Qty::ONE,
        });
        let Some((ZoneId::Battlefield, entered)) = self.lki.moved_to(card) else {
            return;
        };
        if let Some(player) = player {
            self.attach_to_player(entered, player);
        } else if let Some(host) = host {
            self.try_attach_entering_permanent(entered, host);
        }
    }
}

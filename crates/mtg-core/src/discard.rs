use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::zone::ZoneId;

impl Game {
    pub(crate) fn discard_cards(&mut self, seat: usize, cards: &[(GroupId, Qty)]) -> Vec<GroupId> {
        let mut landed = Vec::new();
        let mut names = Vec::new();
        for (card, qty) in cards {
            let Some(group) = self.players[seat].hand.find(*card) else {
                continue;
            };
            if let ObjectKind::Card(id) = &group.state.kind {
                names.extend(vec![id.clone(); qty.to_usize().unwrap_or(1)]);
            }
            let madness = self.madness_of(seat, *card);
            if madness.is_empty() {
                landed.push(self.discard_card(seat, *card, qty, ZoneId::Graveyard(seat)));
                continue;
            }
            for _ in 0..qty.to_usize().unwrap_or(1) {
                let exiled = self.discard_card(seat, *card, &Qty::ONE, ZoneId::Exile);
                self.trigger_madness(seat, exiled, madness.clone());
                landed.push(exiled);
            }
        }
        if !names.is_empty() {
            self.log_events.push(LogEvent::Discard {
                seat,
                card_ids: names,
            });
        }
        landed
    }

    fn discard_card(&mut self, seat: usize, card: GroupId, qty: &Qty, to: ZoneId) -> GroupId {
        if let Some(group) = self.players[seat].hand.find(card) {
            self.lki
                .record(card, group.state.clone(), ZoneId::Hand(seat));
        }
        self.discarding = self
            .catalog
            .may_have_keyword(mtg_ir::KeywordId::Mayhem)
            .then_some(self.turn_number);
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: card,
            from: ZoneId::Hand(seat),
            to,
            qty: qty.clone(),
        });
        self.discarding = None;
        let landed = self.lki.moved_to(card).map_or(card, |(_, id)| id);
        self.game_events.push(GameEvent {
            kind: GameEventKind::Discard {
                player: seat,
                card: Some(landed),
            },
            qty: qty.clone(),
        });
        landed
    }

    pub(crate) fn discard_hand_cards(&mut self, seat: usize, cards: &[GroupId]) -> Vec<GroupId> {
        let cards: Vec<_> = cards.iter().map(|id| (*id, Qty::ONE)).collect();
        self.discard_cards(seat, &cards)
    }
}

use crate::decision::{DecisionError, DecisionRequest, HandCardsPurpose};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::zone::ZoneId;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::ContinuousModification;

pub type CardsToDiscard = (usize, GroupId, Vec<(GroupId, Qty)>);

impl Game {
    pub(crate) fn discard_by_effect(&mut self, seat: usize, cards: &[(GroupId, Qty)]) -> u32 {
        let nonlands = self.nonland_cards(seat, cards);
        let Some(source) = self
            .library_top_ability_source(seat, &ContinuousModification::DiscardToLibraryTop)
            .filter(|_| !cards.is_empty())
        else {
            self.discard_cards(seat, cards);
            return nonlands;
        };
        self.discards_to_place.push((seat, source, cards.to_vec()));
        self.ask_where_discards_go();
        0
    }

    fn nonland_cards(&self, seat: usize, cards: &[(GroupId, Qty)]) -> u32 {
        cards
            .iter()
            .filter(|(card, _)| {
                self.players[seat]
                    .hand
                    .find(*card)
                    .and_then(|g| self.get_card_def(&g.state.kind))
                    .is_some_and(|def| !def.face.card_types.contains(&CardType::Land))
            })
            .map(|(_, qty)| qty.to_usize().unwrap_or(0) as u32)
            .sum()
    }

    fn ask_where_discards_go(&mut self) {
        if self.pending_request.is_some() {
            return;
        }
        let Some((seat, source, cards)) = self.discards_to_place.first() else {
            return;
        };
        let source = *source;
        let asker = self.entering_asker(source);
        self.pending_request = Some(DecisionRequest::ChooseHandCards {
            seat: *seat,
            object: source,
            options: cards.iter().map(|(card, _)| *card).collect(),
            min: 0,
            max: Some(
                cards
                    .iter()
                    .map(|(_, qty)| qty.to_usize().unwrap_or(0) as u32)
                    .sum(),
            ),
            purpose: HandCardsPurpose::DiscardToLibrary,
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    pub(crate) fn place_discards(&mut self, to_library: &[GroupId]) -> Result<(), DecisionError> {
        let illegal = |why: &str| DecisionError::InvalidDecision(why.to_string());
        let Some((seat, _, mut cards)) = self.discards_to_place.first().cloned() else {
            return Err(illegal("No discard is waiting"));
        };
        for chosen in to_library {
            let left = cards
                .iter_mut()
                .find(|(card, qty)| card == chosen && !qty.is_zero())
                .ok_or_else(|| illegal("That card is not discarded"))?;
            left.1 -= &Qty::ONE;
        }
        self.discards_to_place.remove(0);
        self.pending_request = None;
        cards.retain(|(_, qty)| !qty.is_zero());
        let nonlands = self.nonland_cards(seat, &cards);
        for card in to_library {
            self.discard_card(seat, *card, &Qty::ONE, ZoneId::Library(seat));
        }
        if !to_library.is_empty() {
            self.log_events.push(LogEvent::Note(format!(
                "Seat {} puts {} discarded card{} on top of their library",
                seat + 1,
                to_library.len(),
                if to_library.len() == 1 { "" } else { "s" }
            )));
        }
        self.discard_cards(seat, &cards);
        if let Some(res) = self.pending_resolution.as_mut() {
            res.context.last_nonland_discarded = nonlands;
        }
        self.ask_where_discards_go();
        if self.pending_request.is_none() {
            self.finish_learn_discard();
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }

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

    fn discard_card(&mut self, seat: usize, card: GroupId, qty: &Qty, to_zone: ZoneId) -> GroupId {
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
            to: to_zone,
            qty: qty.clone(),
        });
        self.discarding = None;
        let landed = self.lki.moved_to(card).map_or(card, |(_, id)| id);
        let seen = !matches!(to_zone, ZoneId::Library(_));
        self.game_events.push(GameEvent {
            kind: GameEventKind::Discard {
                player: seat,
                card: seen.then_some(landed),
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

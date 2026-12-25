use crate::decision::{Decision, DecisionError, DecisionRequest, GraveyardCardsPurpose};
use crate::game::{Game, LogEvent};
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitingDraw {
    pub seat: usize,
    pub count: usize,
}

struct DredgeCard {
    group: GroupId,
    mills: usize,
}

impl Game {
    fn dredge_cards(&self, seat: usize) -> Vec<DredgeCard> {
        let library = self.players[seat].library.total_count();
        let zone = ZoneId::Graveyard(seat);
        let mut cards = Vec::new();
        if !self.may_have_keyword(KeywordId::Dredge) {
            return cards;
        }
        for group in self.players[seat].graveyard.iter_top_to_bottom() {
            let most = self
                .abilities_in_zone(group, zone)
                .iter()
                .filter_map(|ability| match ability.as_ref() {
                    Ability::KeywordWith(keyword) if keyword.kind == KeywordId::Dredge => {
                        match &keyword.value {
                            Some(Value::Fixed(mills)) if *mills <= library => mills.to_usize(),
                            _ => None,
                        }
                    }
                    _ => None,
                })
                .max();
            cards.extend(most.map(|mills| DredgeCard {
                group: group.id,
                mills,
            }));
        }
        cards
    }

    pub(crate) fn dredge_takes_over(&mut self, seat: usize, count: usize) -> bool {
        let draw = WaitingDraw { seat, count };
        if !self.waiting_draws.is_empty() {
            self.waiting_draws.push(draw);
            return true;
        }
        if self.draws_allowed(seat) == 0 {
            return false;
        }
        let cards = self.dredge_cards(seat);
        let Some(first) = cards.first() else {
            return false;
        };
        let object = first.group;
        self.waiting_draws.push(draw);
        if self.pending_request.is_none() {
            self.pending_request = Some(DecisionRequest::ChooseGraveyardCards {
                seat,
                object,
                options: cards.iter().map(|card| card.group).collect(),
                max: Some(1),
                min_mana_value: 0,
                min_cards: 0,
                cost: false,
                purpose: GraveyardCardsPurpose::Dredge {
                    mills: cards.iter().map(|card| card.mills as u32).collect(),
                },
                cancellable: false,
                source_name: String::new(),
                text: String::new(),
            });
        }
        true
    }

    pub(crate) fn is_asked_to_dredge(&self) -> bool {
        matches!(
            self.pending_request,
            Some(DecisionRequest::ChooseGraveyardCards {
                purpose: GraveyardCardsPurpose::Dredge { .. },
                ..
            })
        )
    }

    pub(crate) fn resume_waiting_draws(&mut self) {
        while self.pending_request.is_none() && !self.waiting_draws.is_empty() {
            let mut later = std::mem::take(&mut self.waiting_draws);
            let next = later.remove(0);
            self.raw_draw_cards(next.seat, next.count);
            self.waiting_draws.append(&mut later);
        }
    }

    pub(crate) fn drop_waiting_draws(&mut self, seat: usize) {
        let asked = self.is_asked_to_dredge()
            && self.pending_request.as_ref().and_then(|r| r.seat()) == Some(seat);
        self.waiting_draws.retain(|draw| draw.seat != seat);
        if asked {
            self.pending_request = None;
            self.resume_after_replacement();
        }
    }

    pub(crate) fn apply_dredge(&mut self, choices: Vec<GroupId>) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseGraveyardCards {
            seat,
            options,
            purpose: GraveyardCardsPurpose::Dredge { mills },
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "No draw can be replaced".to_string(),
            ));
        };
        let chosen = match choices.as_slice() {
            [] => None,
            [card] => Some(options.iter().position(|id| id == card).ok_or_else(|| {
                DecisionError::InvalidDecision("That card cannot be dredged".to_string())
            })?),
            _ => {
                return Err(DecisionError::InvalidDecision(
                    "Only one card can replace a draw".to_string(),
                ));
            }
        };
        self.pending_request = None;
        let mut later = std::mem::take(&mut self.waiting_draws);
        let left = later.first_mut().map_or(0, |draw| {
            draw.count -= 1;
            draw.count
        });
        if left == 0 && !later.is_empty() {
            later.remove(0);
        }
        match chosen {
            None => self.draw_without_dredge(seat, 1),
            Some(place) => {
                self.mill_cards(seat, mills[place] as usize);
                if let Some((zone, card)) = self.card_to_return(options[place], false) {
                    if let ObjectKind::Card(card_id) = &card.kind {
                        let name = self.card_name(card_id);
                        self.log_events.push(LogEvent::Note(format!(
                            "Seat {} dredges {name} and mills {} card{}",
                            seat + 1,
                            mills[place],
                            if mills[place] == 1 { "" } else { "s" }
                        )));
                    }
                    self.lki.record(options[place], card, zone);
                }
                self.apply_and_execute_event(PendingEvent::ZoneChange {
                    under: None,
                    object: options[place],
                    from: ZoneId::Graveyard(seat),
                    to: ZoneId::Hand(seat),
                    qty: Qty::ONE,
                });
            }
        }
        self.waiting_draws.append(&mut later);
        self.decision_log
            .push(Decision::ChooseGraveyardCards { choices });
        self.resume_after_replacement();
        Ok(())
    }
}

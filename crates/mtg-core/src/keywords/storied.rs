use crate::game::{Game, LogEvent};
use crate::qty::Qty;
use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::keyword::KeywordId;

const PERMANENTS_FOR_A_STORY: u64 = 3;

impl Game {
    fn may_get_an_enduring_story(&self, seat: usize) -> bool {
        let player = &self.players[seat];
        !player.lost && !player.enduring_story
    }

    fn controls_a_storied_permanent(&self, seat: usize) -> bool {
        self.battlefield.groups.iter().any(|group| {
            self.with_characteristics(group, |chars| {
                chars.controller == seat && chars.keywords.contains(&KeywordId::Storied)
            })
        })
    }

    fn controls_a_story(&self, seat: usize) -> bool {
        self.battlefield
            .groups
            .iter()
            .filter(|group| {
                self.with_characteristics(group, |chars| {
                    chars.controller == seat
                        && (chars.card_types.contains(&CardType::Artifact)
                            || chars.supertypes.contains(&SuperType::Legendary)
                            || chars.subtypes.iter().any(|subtype| subtype == "Saga"))
                })
            })
            .fold(Qty::ZERO, |total, group| total + &group.qty)
            >= Qty::from(PERMANENTS_FOR_A_STORY)
    }

    pub(crate) fn check_enduring_story(&mut self) {
        if !self.may_have_keyword(KeywordId::Storied) {
            return;
        }
        for seat in 0..self.players.len() {
            if self.may_get_an_enduring_story(seat)
                && self.controls_a_storied_permanent(seat)
                && self.controls_a_story(seat)
            {
                self.players[seat].enduring_story = true;
                self.bump_characteristics_generation();
                self.log_events.push(LogEvent::Note(format!(
                    "Seat {} has an enduring story for the rest of the game",
                    seat + 1
                )));
            }
        }
    }
}

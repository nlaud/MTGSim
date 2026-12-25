use crate::game::{Game, LogEvent};
use crate::qty::Qty;
use mtg_ir::card_face::CardFace;
use mtg_ir::keyword::KeywordId;

const PERMANENTS_FOR_THE_BLESSING: u64 = 10;

impl Game {
    fn controls_ten_permanents(&self, seat: usize) -> bool {
        self.battlefield
            .groups
            .iter()
            .filter(|group| self.effective_controller(group) == seat)
            .fold(Qty::ZERO, |total, group| total + &group.qty)
            >= Qty::from(PERMANENTS_FOR_THE_BLESSING)
    }

    fn may_get_the_citys_blessing(&self, seat: usize) -> bool {
        let player = &self.players[seat];
        !player.lost && !player.citys_blessing && self.controls_ten_permanents(seat)
    }

    fn get_the_citys_blessing(&mut self, seat: usize) {
        self.players[seat].citys_blessing = true;
        self.bump_characteristics_generation();
        self.log_events.push(LogEvent::Note(format!(
            "Seat {} gets the city's blessing",
            seat + 1
        )));
    }

    pub(crate) fn check_citys_blessing(&mut self) {
        for seat in 0..self.players.len() {
            if !self.may_get_the_citys_blessing(seat) {
                continue;
            }
            let ascends = self.battlefield.groups.iter().any(|group| {
                self.effective_controller(group) == seat
                    && self.with_characteristics(group, |c| c.keywords.contains(&KeywordId::Ascend))
            });
            if ascends {
                self.get_the_citys_blessing(seat);
            }
        }
    }

    pub(crate) fn ascend_as_spell_resolves(&mut self, face: &CardFace, controller: usize) {
        if face.keywords.contains(&KeywordId::Ascend) && self.may_get_the_citys_blessing(controller)
        {
            self.get_the_citys_blessing(controller);
        }
    }
}

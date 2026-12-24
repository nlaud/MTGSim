use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::qty::Qty;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DayNight {
    Day,
    Night,
}

impl Game {
    pub fn day_night_name(&self) -> &'static str {
        match self.day_night {
            Some(DayNight::Day) => "day",
            Some(DayNight::Night) => "night",
            None => "neither",
        }
    }

    pub(crate) fn action_become_day_night(&mut self, eff: &mtg_ir::effect::Effect) {
        let mtg_ir::effect::Effect::BecomeDayNight { night, from_other } = eff else {
            return;
        };
        let wanted = if *night {
            DayNight::Night
        } else {
            DayNight::Day
        };
        if *from_other && self.day_night == Some(wanted) {
            return;
        }
        if *from_other && self.day_night.is_none() {
            return;
        }
        self.set_day_night(wanted);
    }

    pub(crate) fn set_day_night(&mut self, wanted: DayNight) {
        let before = self.day_night.replace(wanted);
        if before.is_some_and(|before| before != wanted) {
            self.game_events.push(GameEvent {
                kind: GameEventKind::DayNightChanges,
                qty: Qty::ONE,
            });
        }
        self.bump_characteristics_generation();
    }

    pub(crate) fn check_day_night_change(&mut self) {
        match self.day_night {
            Some(DayNight::Day) if self.last_turn_spells == 0 => {
                self.set_day_night(DayNight::Night);
            }
            Some(DayNight::Night) if self.last_turn_spells >= 2 => {
                self.set_day_night(DayNight::Day);
            }
            _ => {}
        }
        self.keep_day_and_night();
    }
}

//! The day and night designation (rules 732 and 703.4b).

use crate::game::Game;

/// Whether it is day or night. A game with neither has no designation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DayNight {
    Day,
    Night,
}

impl Game {
    /// The designation as a word for tests and logs.
    pub fn day_night_name(&self) -> &'static str {
        match self.day_night {
            Some(DayNight::Day) => "day",
            Some(DayNight::Night) => "night",
            None => "neither",
        }
    }

    /// "It becomes day" or "night becomes day" (rules 732.1 and 732.1a): the game gains the
    /// designation and loses the other one. "Day becomes night" does nothing at night, or with
    /// neither designation.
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
        self.day_night = Some(wanted);
        self.bump_characteristics_generation();
    }

    /// Rules 703.4b and 732.2: as the untap step begins, it becomes night when it is day and the
    /// last turn's active player cast no spells, and it becomes day when it is night and that
    /// player cast two or more. With no designation nothing happens.
    pub(crate) fn check_day_night_change(&mut self) {
        match self.day_night {
            Some(DayNight::Day) if self.last_turn_spells == 0 => {
                self.day_night = Some(DayNight::Night);
            }
            Some(DayNight::Night) if self.last_turn_spells >= 2 => {
                self.day_night = Some(DayNight::Day);
            }
            _ => {}
        }
    }
}

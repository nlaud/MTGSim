use crate::game::Game;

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
        self.day_night = Some(wanted);
        self.bump_characteristics_generation();
    }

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

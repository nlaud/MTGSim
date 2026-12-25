use crate::day_night::DayNight;
use crate::game::Game;
use crate::object::GroupId;
use mtg_ir::keyword::KeywordId;

const FRONT: usize = 0;
const BACK: usize = 1;

pub(crate) fn turns_with_the_day(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Daybound) || keywords.contains(&KeywordId::Nightbound)
}

impl Game {
    fn any_permanent_with(&self, kind: KeywordId) -> bool {
        self.battlefield
            .groups
            .iter()
            .any(|group| self.with_characteristics(group, |c| c.keywords.contains(&kind)))
    }

    pub(crate) fn keep_day_and_night(&mut self) {
        if self.day_night.is_none() {
            if self.any_permanent_with(KeywordId::Daybound) {
                self.set_day_night(DayNight::Day);
            } else if self.any_permanent_with(KeywordId::Nightbound) {
                self.set_day_night(DayNight::Night);
            }
        }
        let (kind, face) = match self.day_night {
            Some(DayNight::Day) => (KeywordId::Nightbound, BACK),
            Some(DayNight::Night) => (KeywordId::Daybound, FRONT),
            None => return,
        };
        let turning: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|group| !group.state.face_down && group.state.current_face == face)
            .filter(|group| self.with_characteristics(group, |c| c.keywords.contains(&kind)))
            .map(|group| group.id)
            .collect();
        if turning.is_empty() {
            return;
        }
        self.as_one_simultaneous_change(|game| {
            for group in turning {
                let _ = crate::multiface::turn_over(game, group);
            }
        });
    }

    pub(crate) fn enter_with_back_face_up(&mut self, entering: GroupId) {
        if std::mem::take(&mut self.enters_transformed)
            && let Some(group) = self.battlefield.find_mut(entering)
        {
            group.state.current_face = BACK;
            self.bump_characteristics_generation();
            return;
        }
        if self.day_night != Some(DayNight::Night) {
            return;
        }
        let turns = self.battlefield.find(entering).is_some_and(|group| {
            group.state.current_face == FRONT
                && self.with_characteristics(group, |c| c.keywords.contains(&KeywordId::Daybound))
                && crate::multiface::is_double_faced(self, &group.state)
        });
        if turns && let Some(group) = self.battlefield.find_mut(entering) {
            group.state.current_face = BACK;
            self.bump_characteristics_generation();
        }
    }

    pub(crate) fn would_enter_as_a_spell_face(&self, spell: &crate::object::Group) -> bool {
        self.day_night == Some(DayNight::Night)
            && !spell.state.face_down
            && spell.state.current_face == FRONT
            && self
                .compute_characteristics(spell)
                .keywords
                .contains(&KeywordId::Daybound)
            && crate::multiface::is_double_faced(self, &spell.state)
            && crate::multiface::destination_is_instant_or_sorcery(
                self.catalog.as_ref(),
                &spell.state.kind,
                FRONT,
            )
    }
}

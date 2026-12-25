use super::keyword_abilities;
use crate::continuous::ComputedCharacteristics;
use crate::game::Game;
use crate::object::GroupId;
use mtg_ir::Ability;
use mtg_ir::continuous::{ContinuousModification, KeywordPlace};

impl Game {
    pub(crate) fn keywords_among(
        &self,
        among: &ContinuousModification,
        seat: usize,
        source: GroupId,
    ) -> Vec<ContinuousModification> {
        let ContinuousModification::KeywordsAmong {
            kinds,
            card_type,
            place,
        } = among
        else {
            return vec![among.clone()];
        };
        let mut found = Vec::new();
        let mut read = |chars: &ComputedCharacteristics| {
            if card_type.is_some_and(|t| !chars.card_types.contains(&t)) {
                return;
            }
            for kind in kinds {
                let plain = chars
                    .keywords
                    .contains(kind)
                    .then_some(ContinuousModification::AddKeyword(*kind));
                let variants = keyword_abilities(&chars.abilities, *kind).map(|keyword| {
                    ContinuousModification::AddAbility(Box::new(Ability::KeywordWith(
                        keyword.clone(),
                    )))
                });
                for modification in plain.into_iter().chain(variants) {
                    if !found.contains(&modification) {
                        found.push(modification);
                    }
                }
            }
        };
        let printed = |group: &crate::object::Group| {
            ComputedCharacteristics::from_base(&group.state, self.catalog.as_ref())
        };
        match place {
            KeywordPlace::YouControl => {
                for group in &self.battlefield.groups {
                    self.with_characteristics(group, |chars| {
                        if chars.controller == seat {
                            read(chars);
                        }
                    });
                }
            }
            KeywordPlace::YourGraveyard | KeywordPlace::AnyGraveyard => {
                for player in &self.players {
                    if *place == KeywordPlace::AnyGraveyard || player.seat == seat {
                        for group in player.graveyard.iter_top_to_bottom() {
                            read(&printed(group));
                        }
                    }
                }
            }
            KeywordPlace::ExiledWithSource => {
                for group in &self.exile.groups {
                    let linked = group
                        .state
                        .exiled_with
                        .is_some_and(|link| link.source == source && link.grant.is_none());
                    if linked && !group.state.face_down {
                        read(&printed(group));
                    }
                }
            }
        }
        found
    }
}

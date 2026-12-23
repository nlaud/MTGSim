use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{AbilityOnStack, GroupId, ObjectState};
use crate::qty::Qty;
use mtg_ir::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::keyword::KeywordId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Crewing {
    pub cant: bool,
    pub more: i32,
    pub uses_toughness: bool,
}

pub(crate) fn crewed(creature: &ObjectState, vehicle: &ObjectState) -> bool {
    creature
        .crewed
        .iter()
        .any(|mark| vehicle.crewed_as.contains(mark))
}

impl Game {
    pub(crate) fn crew_options(&self, seat: usize, vehicle: GroupId) -> Vec<(GroupId, Qty, i32)> {
        self.tappable_power(seat, vehicle, |crewing, power, toughness| {
            let power = if crewing.uses_toughness {
                toughness
            } else {
                power
            };
            (!crewing.cant).then(|| power.unwrap_or(0).saturating_add(crewing.more))
        })
    }

    pub(crate) fn station_options(
        &self,
        seat: usize,
        permanent: GroupId,
    ) -> Vec<(GroupId, Qty, i32)> {
        self.tappable_power(seat, permanent, |_, power, _| power.filter(|p| *p > 0))
    }

    fn tappable_power(
        &self,
        seat: usize,
        source: GroupId,
        power_of: impl Fn(Crewing, Option<i32>, Option<i32>) -> Option<i32>,
    ) -> Vec<(GroupId, Qty, i32)> {
        self.battlefield
            .groups
            .iter()
            .filter(|group| !group.state.tapped)
            .filter_map(|group| {
                let others = if group.id == source {
                    group.qty.clone() - Qty::ONE
                } else {
                    group.qty.clone()
                };
                let power = self.with_characteristics(group, |chars| {
                    (chars.controller == seat && chars.card_types.contains(&CardType::Creature))
                        .then(|| power_of(chars.crewing, chars.power, chars.toughness))
                        .flatten()
                })?;
                others.is_positive().then_some((group.id, others, power))
            })
            .collect()
    }

    pub(crate) fn power_to_crew(&self, seat: usize, vehicle: GroupId) -> i64 {
        self.crew_options(seat, vehicle)
            .iter()
            .fold(0, |total: i64, (_, qty, power)| {
                let count = qty.to_i64().unwrap_or(i64::MAX);
                total.saturating_add(count.saturating_mul(i64::from(*power).max(0)))
            })
    }

    pub(crate) fn tap_crew(
        &mut self,
        vehicle: GroupId,
        mark: GroupId,
        crew: Vec<(GroupId, Qty)>,
    ) -> Qty {
        let mut creatures = Qty::ZERO;
        for (creature, qty) in crew {
            let tapped = self
                .modify_battlefield_state(creature, &qty, |state| {
                    state.tapped = true;
                    state.crewed.insert(mark);
                })
                .unwrap_or(creature);
            self.emit_becomes_tapped(tapped, qty.clone());
            self.game_events.push(GameEvent {
                kind: GameEventKind::Crews {
                    creature: tapped,
                    vehicle,
                },
                qty: qty.clone(),
            });
            creatures += qty;
        }
        creatures
    }

    pub(crate) fn tap_for_station(&mut self, creature: GroupId) {
        let tapped = self
            .modify_battlefield_state(creature, &Qty::ONE, |state| state.tapped = true)
            .unwrap_or(creature);
        self.emit_becomes_tapped(tapped, Qty::ONE);
    }

    pub(crate) fn note_crewed(&mut self, ability: &AbilityOnStack) {
        let is_crew = matches!(
            ability.ability,
            Some(Ability::Activated {
                keyword: Some(KeywordId::Crew),
                ..
            })
        );
        if !is_crew || self.battlefield.find(ability.source_group_id).is_none() {
            return;
        }
        self.game_events.push(GameEvent {
            kind: GameEventKind::BecomesCrewed {
                vehicle: ability.source_group_id,
                creatures: ability.x_value.clone().unwrap_or(Qty::ZERO),
            },
            qty: Qty::ONE,
        });
    }
}

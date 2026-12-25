use crate::decision::{AbilityBlock, DecisionError};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{AbilityOnStack, GroupId, ObjectState};
use crate::qty::Qty;
use mtg_ir::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::CrewPower;
use mtg_ir::keyword::KeywordId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PowerAs {
    pub more: i32,
    pub uses_toughness: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Crewing {
    pub cant: bool,
    pub crews: PowerAs,
    pub saddles: PowerAs,
    pub stations: PowerAs,
}

impl Crewing {
    pub(crate) fn count_as(&mut self, power: &CrewPower) {
        for (counts, own) in [
            (power.crews, &mut self.crews),
            (power.saddles, &mut self.saddles),
            (power.stations, &mut self.stations),
        ] {
            if counts {
                own.more = own.more.saturating_add(power.more);
                own.uses_toughness |= power.uses_toughness;
            }
        }
    }

    fn amount(self, keyword: KeywordId, power: Option<i32>, toughness: Option<i32>) -> Option<i32> {
        let own = match keyword {
            KeywordId::Saddle => self.saddles,
            KeywordId::Station => self.stations,
            KeywordId::Teamwork => PowerAs::default(),
            _ if self.cant => return None,
            _ => self.crews,
        };
        let base = if own.uses_toughness { toughness } else { power };
        Some(base.unwrap_or(0).saturating_add(own.more))
    }
}

pub(crate) fn total_power(options: &[(GroupId, Qty, i32)]) -> i64 {
    options.iter().fold(0, |total: i64, (_, qty, power)| {
        let count = qty.to_i64().unwrap_or(i64::MAX);
        total.saturating_add(count.saturating_mul(i64::from(*power).max(0)))
    })
}

pub(crate) fn check_crew(
    choices: &[(GroupId, Qty)],
    options: &[(GroupId, Qty, i32)],
    power: u32,
) -> Result<(), DecisionError> {
    let wrong = |why: &str| Err(DecisionError::InvalidDecision(why.to_string()));
    let mut total = 0i64;
    for (place, (creature, qty)) in choices.iter().enumerate() {
        let Some((_, available, each)) = options.iter().find(|(option, _, _)| option == creature)
        else {
            return wrong("Chosen creature cannot be tapped for this");
        };
        if qty > available
            || !qty.is_positive()
            || choices[..place]
                .iter()
                .any(|(earlier, _)| earlier == creature)
        {
            return wrong("Tapping more creatures than there are");
        }
        total = total.saturating_add(
            qty.to_i64()
                .unwrap_or(i64::MAX)
                .saturating_mul(i64::from(*each)),
        );
    }
    let any_creature_will_do = power == 0;
    if !any_creature_will_do && total < i64::from(power) {
        return wrong("The creatures do not have enough total power");
    }
    Ok(())
}

pub(crate) fn crewed(creature: &ObjectState, vehicle: &ObjectState) -> bool {
    creature
        .crewed
        .iter()
        .any(|mark| vehicle.crewed_as.contains(mark))
}

pub fn fewest_to_tap(
    keyword: KeywordId,
    power: u32,
    options: &[(GroupId, Qty, i32)],
) -> Option<Vec<(GroupId, Qty)>> {
    if keyword == KeywordId::Station {
        return options
            .iter()
            .rev()
            .max_by_key(|(_, _, power)| *power)
            .map(|(creature, _, _)| vec![(*creature, Qty::ONE)]);
    }
    let mut needed = i64::from(power);
    let mut choices = Vec::new();
    for (creature, qty, each) in options {
        if needed <= 0 {
            break;
        }
        let each = i64::from(*each);
        if each <= 0 {
            continue;
        }
        let take = ((needed + each - 1) / each).min(qty.to_i64().unwrap_or(i64::MAX));
        choices.push((*creature, Qty::from(take)));
        needed -= take.saturating_mul(each);
    }
    (needed <= 0).then_some(choices)
}

impl Game {
    pub(crate) fn crew_options(
        &self,
        seat: usize,
        source: GroupId,
        keyword: KeywordId,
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
                        .then(|| chars.crewing.amount(keyword, chars.power, chars.toughness))
                        .flatten()
                })?;
                others.is_positive().then_some((group.id, others, power))
            })
            .collect()
    }

    pub(crate) fn has_the_power(
        &self,
        seat: usize,
        permanent: GroupId,
        keyword: KeywordId,
        needed: u32,
    ) -> Result<bool, AbilityBlock> {
        let power = total_power(&self.crew_options(seat, permanent, keyword));
        if power < i64::from(needed) {
            return Err(AbilityBlock::NotEnoughCrewPower);
        }
        Ok(true)
    }

    pub(crate) fn tap_crew(
        &mut self,
        vehicle: GroupId,
        mark: GroupId,
        crew: Vec<(GroupId, Qty)>,
        saddles: bool,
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
                    saddles,
                },
                qty: qty.clone(),
            });
            creatures += qty;
        }
        creatures
    }

    pub(crate) fn tap_for_station(&mut self, creature: GroupId) -> GroupId {
        let mark = self.gen_group_id();
        let tapped = self
            .modify_battlefield_state(creature, &Qty::ONE, |state| {
                state.tapped = true;
                state.crewed.insert(mark);
            })
            .unwrap_or(creature);
        self.emit_becomes_tapped(tapped, Qty::ONE);
        mark
    }

    pub(crate) fn power_of_the_tapped(&self, mark: Option<GroupId>) -> Qty {
        let Some(mark) = mark else {
            return Qty::ZERO;
        };
        let here = self
            .battlefield
            .groups
            .iter()
            .find(|group| group.state.crewed.contains(&mark));
        let power = match here {
            Some(group) => self.with_characteristics(group, |chars| {
                chars
                    .crewing
                    .amount(KeywordId::Station, chars.power, chars.toughness)
            }),
            None => self
                .lki
                .snapshots()
                .find(|snapshot| snapshot.state.crewed.contains(&mark))
                .and_then(|snapshot| snapshot.types.as_ref()?.power),
        };
        Qty::from(i64::from(power.unwrap_or(0).max(0)))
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

use crate::filter::Filter;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TargetFilter {
    /// Any target (creature or player, rule 115.4).
    AnyTarget,
    Player,
    Opponent,
    Permanent(Filter),
    /// Target card in its owner's graveyard that matches the filter, from the graveyard of the
    /// player who controls the spell or ability ("target creature card from your graveyard").
    CardInYourGraveyard(Filter),
    Spell(Filter),
    Ability(Filter),
    /// Per-opponent target slot: expanded to one slot per opponent at cast time (Rule 115.1c).
    PerOpponent(Box<TargetFilter>),
    /// Target card in any player's graveyard that matches the filter ("from a graveyard").
    CardInAnyGraveyard(Filter),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TargetChooser {
    #[default]
    Controller,
    /// One of the controller's opponents ("of an opponent's choice").
    Opponent,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct TargetSpec {
    pub filter: TargetFilter,
    pub count: u32,
    /// Who picks this target; an opponent when the text says "of an opponent's choice".
    #[serde(default)]
    pub chooser: TargetChooser,
    /// "Up to N targets": each slot may stay empty, even all of them (rule 115.6).
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub up_to: bool,
    /// "Another target": this target must differ from that many targets before it.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[ts(as = "Option<u32>", optional)]
    pub differs_from: u32,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

impl TargetSpec {
    pub fn new(filter: TargetFilter, count: u32) -> Self {
        Self {
            filter,
            count,
            chooser: TargetChooser::Controller,
            up_to: false,
            differs_from: 0,
        }
    }

    pub fn differs_from(mut self, earlier: usize) -> Self {
        self.differs_from = u32::try_from(earlier).unwrap_or(u32::MAX);
        self
    }

    pub fn single(filter: TargetFilter) -> Self {
        Self::new(filter, 1)
    }

    pub fn chosen_by(mut self, chooser: TargetChooser) -> Self {
        self.chooser = chooser;
        self
    }

    pub fn up_to(filter: TargetFilter, count: u32) -> Self {
        Self {
            up_to: true,
            ..Self::new(filter, count)
        }
    }

    pub fn into_slots(specs: Vec<TargetSpec>) -> Vec<TargetSpec> {
        let mut slots: Vec<TargetSpec> = Vec::new();
        let mut starts = Vec::new();
        for spec in specs {
            let start = slots.len();
            let earliest = starts
                .iter()
                .rev()
                .take(spec.differs_from as usize)
                .next_back()
                .copied()
                .unwrap_or(start);
            starts.push(start);
            let count = spec.count.max(1);
            for copy in 0..count {
                let earlier = if spec.differs_from == 0 {
                    0
                } else {
                    start - earliest + copy as usize
                };
                slots.push(
                    TargetSpec {
                        up_to: spec.up_to,
                        ..TargetSpec::new(spec.filter.clone(), count)
                    }
                    .chosen_by(spec.chooser)
                    .differs_from(earlier),
                );
            }
        }
        slots
    }

    pub fn slots_that_differ(slots: &[TargetSpec], index: usize) -> std::ops::Range<usize> {
        let group = Self::slot_groups(slots)
            .into_iter()
            .find(|group| group.contains(&index))
            .map_or(index, |group| group.start);
        let earlier = slots
            .get(index)
            .map_or(0, |slot| slot.differs_from as usize);
        group.min(index.saturating_sub(earlier))..index
    }

    pub fn slot_groups(slots: &[TargetSpec]) -> Vec<std::ops::Range<usize>> {
        let mut groups = Vec::new();
        let mut start = 0;
        while start < slots.len() {
            let end = (start + slots[start].count.max(1) as usize).min(slots.len());
            groups.push(start..end);
            start = end;
        }
        groups
    }
}

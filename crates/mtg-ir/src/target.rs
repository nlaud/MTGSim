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
}

impl TargetSpec {
    pub fn new(filter: TargetFilter, count: u32) -> Self {
        Self {
            filter,
            count,
            chooser: TargetChooser::Controller,
            up_to: false,
        }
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
        specs
            .into_iter()
            .flat_map(|spec| {
                let count = spec.count.max(1);
                (0..count).map(move |_| TargetSpec {
                    up_to: spec.up_to,
                    ..TargetSpec::new(spec.filter.clone(), count).chosen_by(spec.chooser)
                })
            })
            .collect()
    }

    pub fn slot_groups(slots: &[TargetSpec]) -> Vec<usize> {
        let mut groups = Vec::with_capacity(slots.len());
        let (mut group, mut index) = (0, 0);
        while index < slots.len() {
            let size = (slots[index].count.max(1) as usize).min(slots.len() - index);
            groups.extend(std::iter::repeat_n(group, size));
            index += size;
            group += 1;
        }
        groups
    }
}

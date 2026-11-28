use crate::filter::Filter;
use serde::{Deserialize, Serialize};

/// What kind of object or entity can be targeted (rule 115).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TargetFilter {
    /// Any target (creature or player, rule 115.4).
    AnyTarget,
    /// Target player.
    Player,
    /// Target opponent.
    Opponent,
    /// Target permanent on the battlefield matching filter.
    Permanent(Filter),
    /// Target card in its owner's graveyard that matches the filter, from the graveyard of the
    /// player who controls the spell or ability ("target creature card from your graveyard").
    CardInYourGraveyard(Filter),
    /// Target spell on the stack matching filter.
    Spell(Filter),
    /// Target ability on the stack matching filter.
    Ability(Filter),
    /// Per-opponent target slot: expanded to one slot per opponent at cast time (Rule 115.1c).
    PerOpponent(Box<TargetFilter>),
}

/// A target specification for a spell or ability.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct TargetSpec {
    pub filter: TargetFilter,
    pub count: u32,
}

impl TargetSpec {
    pub fn new(filter: TargetFilter, count: u32) -> Self {
        Self { filter, count }
    }

    pub fn single(filter: TargetFilter) -> Self {
        Self { filter, count: 1 }
    }

    /// One slot per target a player must choose: a spec that asks for several targets
    /// ("two target lands") becomes that many slots (rule 115.1d). Each of those slots keeps
    /// the count of its spec, so that `slot_groups` can tell which slots answer one use of the
    /// word "target" (rule 601.2c).
    pub fn into_slots(specs: Vec<TargetSpec>) -> Vec<TargetSpec> {
        specs
            .into_iter()
            .flat_map(|spec| {
                let count = spec.count.max(1);
                (0..count).map(move |_| TargetSpec::new(spec.filter.clone(), count))
            })
            .collect()
    }

    /// For each slot made by `into_slots`, the number of the use of the word "target" it
    /// answers. Slots with the same number must hold different targets (rule 601.2c).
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

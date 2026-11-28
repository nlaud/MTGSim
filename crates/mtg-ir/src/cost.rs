use crate::filter::Filter;
use crate::mana::ManaCost;
use crate::obj_ref::Value;
use serde::{Deserialize, Serialize};

/// Cost to cast a spell or activate an ability (rules 118, 601.2h).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Cost {
    /// Pay a mana cost.
    Mana(ManaCost),
    /// Tap the source permanent ({T}).
    Tap,
    /// Sacrifice the source permanent ("Sacrifice CARDNAME" / "Sacrifice this permanent").
    SacrificeSelf,
    /// Sacrifice one or more permanents matching a filter ("Sacrifice a creature").
    Sacrifice { filter: Filter, count: Value },
    /// Pay an amount of life.
    PayLife(Value),
    /// Put or remove loyalty counters (rule 606.4). Positive puts counters (+N), negative removes counters (-N).
    Loyalty(i64),
    /// Crew N: Tap any number of untapped creatures you control with total power N or more (rule 702.122).
    Crew(u32),
    /// Discard cards matching an amount.
    DiscardCard(Value),
    /// Kicker cost (rule 702.33).
    Kicker(ManaCost),
    /// Flashback alternative cost (rule 702.34).
    Flashback(ManaCost),
}

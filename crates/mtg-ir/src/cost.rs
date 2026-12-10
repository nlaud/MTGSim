use crate::filter::Filter;
use crate::mana::ManaCost;
use crate::obj_ref::{CounterKind, Value};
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
    /// Morph: a creature card may be cast face down for {3} and turned face up for this cost
    /// (rule 702.37).
    Morph(ManaCost),
    /// Megamorph: as morph, and the creature gets a +1/+1 counter when turned face up with it
    /// (rule 702.37b).
    Megamorph(ManaCost),
    /// Disguise: a card may be cast face down for {3} with ward {2}, and turned face up for
    /// this cost (rule 702.168).
    Disguise(ManaCost),
    /// Station: tap another untapped creature you control; the ability puts charge counters
    /// equal to its power on this permanent (rule 702.184).
    Station,
    /// Mutate: the spell may be cast for this cost as a mutating creature spell that merges with
    /// a non-Human creature (rule 702.140a).
    Mutate(ManaCost),
    /// Pay counters that a player has: remove that many from yourself ({E} for energy, rule 107.14, and ticket symbols, rule 107.17a).
    PayPlayerCounters { kind: CounterKind, count: Value },
    /// Untap the source permanent ({Q}, rule 107.6).
    Untap,
    /// The mana cost of a referenced object (rule 107.3h: X is 0 unless on the stack).
    ManaCostOf(crate::obj_ref::ObjRef),
    /// Exile the source card from the graveyard it is in. An ability with this cost works from
    /// the graveyard (rule 113.6j).
    ExileSelfFromGraveyard,
    /// Sacrifice the permanent that granted this ability, which the ability names (rule 201.5a).
    SacrificeGranter,
    /// "As an additional cost to cast this spell, you may exile cards from your graveyard":
    /// any number of them, or at most `max`. The permanent the spell becomes is linked to them
    /// (rule 607.2q).
    MayExileFromGraveyard { filter: Filter, max: Option<u32> },
}

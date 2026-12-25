use crate::filter::Filter;
use crate::keyword::Gift;
use crate::mana::ManaCost;
use crate::obj_ref::{CounterKind, Value};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Cost {
    Mana(ManaCost),
    /// "{X}, where X is ...": generic mana equal to a value that is worked out as the cost is asked
    /// for (rule 702.21b).
    GenericMana(Value),
    Tap,
    SacrificeSelf,
    Sacrifice {
        filter: Filter,
        count: Value,
    },
    PayLife(Value),
    /// Put or remove loyalty counters (rule 606.4). Positive puts counters (+N), negative removes counters (-N).
    Loyalty(i64),
    /// Crew N: Tap any number of untapped creatures you control with total power N or more (rule 702.122).
    Crew(u32),
    Saddle(u32),
    Teamwork(u32),
    PromiseGift(Gift),
    DiscardCard(Value),
    ReturnToHand {
        filter: Filter,
        count: Value,
    },
    Champion {
        filter: Filter,
    },
    /// Craft: exile the permanent itself and the materials, from among the permanents its
    /// controller controls and the cards in their graveyard (rule 702.167a).
    Craft {
        materials: Filter,
        min: u32,
        max: Option<u32>,
    },
    TapUntapped {
        filter: Filter,
        count: Value,
    },
    HandCard {
        filter: Filter,
        action: HandCardAction,
    },
    /// Morph: a creature card may be cast face down for {3} and turned face up for this cost
    /// (rule 702.37).
    Morph(Vec<Cost>),
    /// Megamorph: as morph, and the creature gets a +1/+1 counter when turned face up with it
    /// (rule 702.37b).
    Megamorph(Vec<Cost>),
    /// Disguise: a card may be cast face down for {3} with ward {2}, and turned face up for
    /// this cost (rule 702.168).
    Disguise(Vec<Cost>),
    /// Station: tap another untapped creature you control; the ability puts charge counters
    /// equal to its power on this permanent (rule 702.184).
    Station,
    /// Mutate: the spell may be cast for this cost as a mutating creature spell that merges with
    /// a non-Human creature (rule 702.140a).
    Mutate(ManaCost),
    /// Pay counters that a player has: remove that many from yourself ({E} for energy, rule 107.14, and ticket symbols, rule 107.17a).
    PayPlayerCounters {
        kind: CounterKind,
        count: Value,
    },
    Untap,
    ExertSelf,
    /// The mana cost of a referenced object (rule 107.3h: X is 0 unless on the stack).
    ManaCostOf(crate::obj_ref::ObjRef),
    /// Exile the source card from the graveyard it is in. An ability with this cost works from
    /// the graveyard (rule 113.6j).
    ExileSelfFromGraveyard,
    DiscardSelf,
    RevealSelfFromHand,
    Mill(u32),
    /// Sacrifice the permanent that granted this ability, which the ability names (rule 201.5a).
    SacrificeGranter,
    /// "As an additional cost to cast this spell, you may exile cards from your graveyard":
    /// any number of them, or at most `max`. The permanent the spell becomes is linked to them
    /// (rule 607.2q).
    MayExileFromGraveyard {
        filter: Filter,
        max: Option<u32>,
    },
    Behold {
        filter: Filter,
        quality: String,
        or_pay: Option<ManaCost>,
    },
    Waterbend(ManaCost),
    RemoveCounters {
        counter: CounterKind,
        count: Value,
    },
    PerCounter {
        counter: CounterKind,
        cost: Box<Cost>,
    },
    CollectEvidence(u32),
    Forage,
    ExileOthersFromGraveyard(u32),
    Blight(u32),
    /// An additional cost the player may choose not to pay, or may replace with mana.
    Optional {
        cost: Box<Cost>,
        or_pay: Option<ManaCost>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum HandCardAction {
    Discard,
    Reveal,
    Exile,
}

use crate::filter::Filter;
use crate::qty::Qty;
use serde::{Deserialize, Serialize};

/// Identifies an object or set of objects referenced across steps of an ability (rules 608.2h, 611.2c).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ObjRef {
    /// The i-th chosen target of the spell or ability.
    Target(usize),
    /// The object that is the source of the spell or ability.
    Source,
    /// The set of objects that step `step` of the same ability acted on (e.g. "destroyed this way", "it").
    Result(usize),
    /// The object that triggered the ability ("it", "that creature").
    Triggering,
}

/// Identifies a player or set of players referenced in an ability.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum PlayerRef {
    /// The controller of the ability or spell.
    You,
    /// The controller of the referenced object(s).
    Controller(ObjRef),
    /// The owner of the referenced object(s).
    Owner(ObjRef),
    /// A chosen target player ("target player", "target opponent"). The effect owns the target
    /// slot, so a spell that names two players has two effects.
    Target(crate::target::TargetSpec),
    /// Every player matching a filter.
    Each(Filter),
    /// The player that triggered the ability.
    TriggeringPlayer,
    /// The defending player of an attacking creature: the player it attacks, the controller of
    /// the planeswalker or the protector of the battle it attacks. After the creature leaves
    /// combat, it is the one it was attacking (rule 508.5).
    DefendingPlayer(ObjRef),
}

/// Kinds of counters on objects (rule 122).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CounterKind {
    P1P1,
    M1M1,
    Loyalty,
    Defense,
    Lore,
    /// If it would be dealt damage or destroyed, remove a shield counter instead (rule 122.1c).
    Shield,
    /// If it would become untapped, remove a stun counter instead (rule 122.1d).
    Stun,
    /// A level counter, counted by the level symbols of a leveler (rule 711).
    Level,
    /// A charge counter, counted by the station symbols of a Spacecraft (rule 722).
    Charge,
}

/// Measurable characteristics or properties of an object.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ObjProperty {
    Power,
    Toughness,
    ManaValue,
    Controller,
    Owner,
    Colors,
    CardTypes,
    Subtypes,
    CounterCount(CounterKind),
}

/// Comparison operators for property filters.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Cmp {
    Equal,
    LessOrEqual,
    GreaterOrEqual,
    Less,
    Greater,
}

impl Cmp {
    pub fn compare_i64(&self, a: i64, b: i64) -> bool {
        match self {
            Self::Equal => a == b,
            Self::LessOrEqual => a <= b,
            Self::GreaterOrEqual => a >= b,
            Self::Less => a < b,
            Self::Greater => a > b,
        }
    }
}

/// A value evaluated dynamically during resolution.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Value {
    /// A fixed counted quantity.
    Fixed(Qty),
    /// The variable X value paid or specified.
    X,
    /// An amount carried by the triggering event (e.g. "that much damage", "that many").
    EventAmount,
    /// A property of an object (summed if multiple objects).
    Property { of: ObjRef, prop: ObjProperty },
    /// The number of objects in the referenced set.
    Count(ObjRef),
    /// The number of spells cast this turn by all players, not counting the object that asks.
    OtherSpellsCastThisTurn,
    /// The number of objects matching a filter.
    CountMatching(Filter),
    /// Arithmetic sum of two values.
    Sum(Box<Value>, Box<Value>),
    /// Arithmetic product of two values.
    Product(Box<Value>, Box<Value>),
    /// Arithmetic difference of two values (lhs - rhs).
    Difference(Box<Value>, Box<Value>),
    /// The greatest power among the permanents matching a filter.
    GreatestPower(Filter),
    /// The greatest number of cards one of these players has drawn this turn.
    CardsDrawnThisTurn(PlayerRef),
    /// The number of creatures the controller attacked with this turn (rule 608.2i).
    CreaturesAttackedThisTurn,
    /// The amount the source paid as it entered, as in "the life paid as it entered"
    /// (rule 607.2g).
    ChosenAmount,
    /// A number the game keeps about a player: devotion, party size, crimes and the like. When
    /// several players match, the greatest number counts.
    PlayerStat {
        stat: crate::player_stat::PlayerStat,
        player: PlayerRef,
    },
    /// The result of the die roll in this resolution (rule 706.4), or sum of kept die results.
    DieResult,
    /// The sum of stored die results on the source permanent (rule 706.8).
    StoredDieSum,
    /// A characteristic of a player's commander across all zones (rule 903.3e).
    CommanderProperty {
        player: PlayerRef,
        prop: ObjProperty,
    },
    /// The number of colors in a player's commander's color identity, or undefined if that player
    /// has no commander (rules 903.4 and 903.4f).
    CommanderColorIdentityCount(PlayerRef),
}

impl Value {
    pub fn references_x(&self) -> bool {
        match self {
            Self::X => true,
            Self::Sum(a, b) | Self::Product(a, b) | Self::Difference(a, b) => {
                a.references_x() || b.references_x()
            }
            _ => false,
        }
    }
}

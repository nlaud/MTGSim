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
    /// The object that granted the ability, when the granted ability names it (rule 201.5a).
    Granter,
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
///
/// It travels as a text, so it can be the key of a map: "p1P1", "stun" and so on, and
/// "keyword:flying" for a keyword counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, ts_rs::TS)]
#[ts(
    export,
    type = r#""p1P1" | "m1M1" | "loyalty" | "defense" | "lore" | "shield" | "stun" | "level" | "charge" | "poison" | "energy" | "experience" | "ticket" | "finality" | "hone" | "rad" | `keyword:${string}`"#
)]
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
    /// A player with ten of these loses the game (rules 104.3d and 122.1f).
    Poison,
    /// A resource of a player that effects spend (rule 122.1g).
    Energy,
    /// A tally that a player keeps (rule 122.1h).
    Experience,
    /// A ticket that a player collects (rule 107.17).
    Ticket,
    /// If the permanent would be put into a graveyard from the battlefield, exile it instead
    /// (rule 122.1h).
    Finality,
    /// An Equipment with one gives +1/+0 to the creature it is attached to (rule 122.1j).
    Hone,
    /// Counters of a player that cause a trigger in their precombat main phase (rule 122.1i).
    Rad,
    /// The object has the keyword (rule 122.1b).
    Keyword(crate::keyword::KeywordId),
}

/// The shape of a counter kind on the wire, before it is folded into a text.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum CounterKindWire {
    P1P1,
    M1M1,
    Loyalty,
    Defense,
    Lore,
    Shield,
    Stun,
    Level,
    Charge,
    Poison,
    Energy,
    Experience,
    Ticket,
    Finality,
    Hone,
    Rad,
    Keyword(crate::keyword::KeywordId),
}

impl CounterKind {
    fn to_key(self) -> String {
        let wire = match self {
            Self::P1P1 => CounterKindWire::P1P1,
            Self::M1M1 => CounterKindWire::M1M1,
            Self::Loyalty => CounterKindWire::Loyalty,
            Self::Defense => CounterKindWire::Defense,
            Self::Lore => CounterKindWire::Lore,
            Self::Shield => CounterKindWire::Shield,
            Self::Stun => CounterKindWire::Stun,
            Self::Level => CounterKindWire::Level,
            Self::Charge => CounterKindWire::Charge,
            Self::Poison => CounterKindWire::Poison,
            Self::Energy => CounterKindWire::Energy,
            Self::Experience => CounterKindWire::Experience,
            Self::Ticket => CounterKindWire::Ticket,
            Self::Finality => CounterKindWire::Finality,
            Self::Hone => CounterKindWire::Hone,
            Self::Rad => CounterKindWire::Rad,
            Self::Keyword(kw) => {
                let name = serde_json::to_value(kw)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_default();
                return format!("keyword:{name}");
            }
        };
        serde_json::to_value(wire)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default()
    }

    fn from_key(key: &str) -> Option<Self> {
        let wire = match key.strip_prefix("keyword:") {
            Some(name) => CounterKindWire::Keyword(
                serde_json::from_value(serde_json::Value::String(name.to_string())).ok()?,
            ),
            None => serde_json::from_value(serde_json::Value::String(key.to_string())).ok()?,
        };
        Some(match wire {
            CounterKindWire::P1P1 => Self::P1P1,
            CounterKindWire::M1M1 => Self::M1M1,
            CounterKindWire::Loyalty => Self::Loyalty,
            CounterKindWire::Defense => Self::Defense,
            CounterKindWire::Lore => Self::Lore,
            CounterKindWire::Shield => Self::Shield,
            CounterKindWire::Stun => Self::Stun,
            CounterKindWire::Level => Self::Level,
            CounterKindWire::Charge => Self::Charge,
            CounterKindWire::Poison => Self::Poison,
            CounterKindWire::Energy => Self::Energy,
            CounterKindWire::Experience => Self::Experience,
            CounterKindWire::Ticket => Self::Ticket,
            CounterKindWire::Finality => Self::Finality,
            CounterKindWire::Hone => Self::Hone,
            CounterKindWire::Rad => Self::Rad,
            CounterKindWire::Keyword(kw) => Self::Keyword(kw),
        })
    }
}

impl Serialize for CounterKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_key())
    }
}

impl<'de> Deserialize<'de> for CounterKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let key = String::deserialize(deserializer)?;
        Self::from_key(&key)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown counter kind {key}")))
    }
}

impl CounterKind {
    /// The kind a counter name in a scenario file or card text stands for.
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim().to_lowercase();
        Some(match name.as_str() {
            "+1/+1" | "p1p1" => Self::P1P1,
            "-1/-1" | "m1m1" => Self::M1M1,
            "loyalty" => Self::Loyalty,
            "defense" => Self::Defense,
            "lore" => Self::Lore,
            "shield" => Self::Shield,
            "stun" => Self::Stun,
            "level" => Self::Level,
            "charge" => Self::Charge,
            "poison" => Self::Poison,
            "energy" => Self::Energy,
            "experience" => Self::Experience,
            "ticket" => Self::Ticket,
            "finality" => Self::Finality,
            "hone" => Self::Hone,
            "rad" => Self::Rad,
            other => Self::Keyword(crate::keyword::KeywordId::from_name(other)?),
        })
    }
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
    /// The value of X chosen for a spell or ability (rule 107.3e).
    XValue,
    /// The power after setting effects and before modifying ones and counters (rule 208.4b).
    BasePower,
    /// The toughness after setting effects and before modifying ones and counters
    /// (rule 208.4b).
    BaseToughness,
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
    /// A property of "the exiled card": the cards linked to this ability, summed when there are
    /// several (rule 607.3).
    LinkedExiled(ObjProperty),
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
    /// The number of distinct two-color pairs among permanents matching the filter (rule 105.5).
    ColorPairs(Filter),
    /// The damage in excess of lethal that the effect dealt, as in "the excess damage dealt
    /// this way" (rule 120.4a).
    ExcessDamage,
    /// The number of cards in the hand of the player the ability belongs to.
    CardsInHand,
    /// A number read from a sticker (rules 123.6d, 123.6e, 123.8a).
    StickerStat(crate::sticker::StickerStat),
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

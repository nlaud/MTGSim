use crate::filter::Filter;
use crate::obj_ref::{CounterKind, Value};
use crate::trigger::{Condition, DamageTargetFilter, PlayerFilter, StepPattern};
use crate::zone::ZoneKind;
use serde::{Deserialize, Serialize};

/// Characteristics chosen as a creature enters the battlefield or turns face up (rule 208.2b).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct EnterCharacteristicOption {
    pub power: i32,
    pub toughness: i32,
    #[serde(default)]
    pub colors: Vec<crate::mana::Color>,
    #[serde(default)]
    pub subtypes: Vec<String>,
    #[serde(default)]
    pub keywords: Vec<crate::keyword::KeywordId>,
}

/// Kind of open-ended choice asked via `DecisionRequest::ChooseNamed` (rules 201.4, 205.3e).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum NamedChoiceKind {
    /// Choosing a card name (rule 201.4), optionally matching Oracle characteristics (rule 201.4a).
    CardName {
        #[serde(default)]
        filter: Option<Filter>,
    },
    /// Choosing a creature subtype (rule 205.3e).
    CreatureType,
    /// Choosing the player who protects a battle (rule 310.11).
    Protector,
}

/// What kind of choice is made as a permanent enters the battlefield (rule 614.1c).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum AsEntersChoice {
    Color,
    Opponent,
    CardType,
    /// Choosing a creature subtype (rule 205.3e).
    CreatureType,
    /// Choosing a card name (rule 201.4), optionally restricted by characteristics (rule 201.4a).
    CardName {
        #[serde(default)]
        filter: Option<Filter>,
    },
    /// Choosing one of two or more P/T and characteristic sets (rule 208.2b).
    CharacteristicOptions {
        options: Vec<EnterCharacteristicOption>,
        #[serde(default)]
        as_turned_face_up: bool,
    },
    /// One of several words that have no rules meaning of their own, as in "choose Khans or
    /// Dragons" (rule 607.2f). The words are in the order the card lists them.
    Words {
        words: Vec<String>,
    },
    /// "As this enters, you may pay N life" and optionally "If you don't, it enters tapped".
    /// Its other abilities can ask whether the cost was paid as it entered (rule 607.2g).
    MayPayLife {
        amount: u32,
        tapped_if_unpaid: bool,
    },
    /// "As this enters, pay any amount of life." Its other abilities can refer to the life
    /// paid (rule 607.2g).
    PayAnyLife,
    /// "As this enters, exile any number of <cards> from your graveyard": other objects change
    /// zones as it enters (rule 614.13).
    ExileFromGraveyard {
        filter: Filter,
    },
    /// "As this enters, choose a <permanent>" (rule 707.2c).
    Permanent {
        filter: Filter,
    },
}

/// A value an object remembers from an "as this enters, choose ..." ability, which linked
/// abilities of the same object refer to (rule 607.2d).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ChosenValue {
    Color {
        color: crate::mana::Color,
    },
    CardType {
        card_type: crate::card_type::CardType,
    },
    /// A chosen creature subtype (rule 205.3e).
    CreatureType {
        creature_type: String,
    },
    /// A chosen card name (rule 201.4) and its interchangeable canonical key if any (rule 201.4g).
    CardName {
        name: String,
        #[serde(default)]
        interchangeable_key: Option<String>,
    },
    /// A chosen set of P/T and characteristics as the permanent entered or turned face up (rule 208.2b).
    Characteristics {
        index: usize,
        option: EnterCharacteristicOption,
    },
    /// A seat.
    Player {
        seat: usize,
    },
    /// The word at this place in the list of the "choose <word> or <word>" ability (rule 607.2f).
    Word {
        index: usize,
    },
    /// Whether the cost of an "as this enters, you may pay" ability was paid (rule 607.2g).
    Paid {
        paid: bool,
    },
    /// The amount a player paid as the object entered, as in "pay any amount of life"
    /// (rule 607.2g).
    Amount {
        amount: u32,
    },
    /// A permanent chosen as the object entered (rule 707.2c).
    Object {
        id: u64,
    },
}

impl ChosenValue {
    /// The name that objects must share to have the chosen name: names that are
    /// interchangeable count as one (rules 201.4g and 607.2d).
    pub fn name_key(&self) -> Option<String> {
        let Self::CardName {
            name,
            interchangeable_key,
        } = self
        else {
            return None;
        };
        Some(
            interchangeable_key
                .as_deref()
                .unwrap_or(name)
                .to_lowercase(),
        )
    }

    /// Whether an object with these types is of the chosen type (rules 205.3e and 607.2d).
    pub fn is_type_of(
        &self,
        card_types: &[crate::card_type::CardType],
        subtypes: &[String],
    ) -> bool {
        match self {
            Self::CardType { card_type } => card_types.contains(card_type),
            Self::CreatureType { creature_type } => subtypes.iter().any(|s| {
                s.eq_ignore_ascii_case(creature_type) || s == crate::continuous::ALL_CREATURE_TYPES
            }),
            _ => false,
        }
    }
}

/// What happens instead of drawing a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DrawReplacementAction {
    Skip,
    ExileTopCard,
    /// "You draw that many cards plus one instead" (rule 121.2a).
    OneMoreCard,
}

/// Modification or prevention applied to damage (rules 614, 615).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DamageModification {
    Double,
    PreventAll,
    /// "Prevent that damage. You gain life equal to the damage prevented this way": the
    /// additional effect happens as the prevention does (rule 615.5).
    PreventAllThenGainLife,
    /// "All damage that would be dealt to you is dealt to the source of the effect instead": the damage
    /// goes to the source of the effect while that is still a creature, planeswalker or battle
    /// (rule 614.9).
    RedirectToSource,
    PreventNext(Value),
    Add(Value),
    /// A static "prevent N of that damage": it prevents at most N of each damage event and is
    /// never used up (rule 615.10).
    Reduce(Value),
}

/// Modification applied to life gain.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum LifeGainModification {
    Add(Value),
    Double,
    /// "you draw that many cards instead": the life gain becomes a draw (rule 616.2).
    DrawThatMany,
}

/// How a replacement effect changes the number of counters put on a permanent (rule 614.16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CounterModification {
    /// "that many plus N"
    Add {
        amount: u32,
    },
    Double,
}

/// An event that a "can't" effect stops from happening (rule 614.17).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ProhibitedEvent {
    PayLife,
    /// A card of this type in a graveyard can't enter the battlefield (rule 614.17d).
    CardEntersFromGraveyard {
        card_type: crate::card_type::CardType,
    },
}

/// Category of replacement or prevention effect (rules 614-616).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ReplacementKind {
    /// "Skip your draw step" and "players skip their upkeep steps": the step or phase of the
    /// player is replaced with nothing (rules 614.1b and 614.10). With `optional`, the player
    /// may skip it, and then does `then` as the first thing of the next step that happens
    /// (rule 614.10b).
    SkipPart {
        player: PlayerFilter,
        part: crate::effect::TurnPart,
        #[serde(default)]
        optional: bool,
        #[serde(default)]
        then: Vec<crate::effect::Effect>,
    },
    /// Permanent enters tapped (self or other matching filter)
    EntersTapped { filter: Option<Filter> },
    /// Permanent enters with counters (self or other matching filter)
    EntersWithCounters {
        filter: Option<Filter>,
        counter: CounterKind,
        count: Value,
    },
    /// "As ~ is turned face up, put N counters on it": applied while it is turned face up,
    /// not afterward (rule 708.11).
    AsTurnedFaceUp { counter: CounterKind, count: Value },
    /// "As this Aura is turned face up, [you may] attach it to <filter>" (rules 303.4k, 614.1e).
    AsTurnedFaceUpAttach {
        filter: Option<Filter>,
        #[serde(default)]
        optional: bool,
    },
    /// "As ~ enters, choose ..."
    AsEntersChoose { choice: AsEntersChoice },
    /// "You may have ~ enter the battlefield as a copy of [filter] [with exceptions]"
    EntersAsCopy {
        filter: Option<Filter>,
        #[serde(default)]
        exceptions: Vec<crate::continuous::ContinuousModification>,
    },
    /// Zone change replacement (e.g. "If this would die, exile instead", "If a card would be put into a graveyard from anywhere, exile instead")
    ZoneChange {
        filter: Option<Filter>,
        from: Option<ZoneKind>,
        to: ZoneKind,
        replacement_to: ZoneKind,
        /// A delayed triggered ability that applying the replacement creates. Its source is the
        /// object with the static ability and its controller is that object's controller when
        /// the replacement applied (rule 603.7f).
        #[serde(default)]
        delayed: Option<Box<crate::trigger::TriggeredAbility>>,
    },
    /// Draw replacement (e.g. skip draw, or exile top card instead)
    Draw {
        player: PlayerFilter,
        step: Option<StepPattern>,
        action: DrawReplacementAction,
    },
    /// Damage replacement / modification / prevention (e.g. double damage, prevent all combat damage, prevent next N damage)
    Damage {
        source_filter: Option<Filter>,
        target_filter: Option<DamageTargetFilter>,
        is_combat: Option<bool>,
        modification: DamageModification,
    },
    /// "Damage can't be prevented" (rule 615.12)
    DamageCantBePrevented,
    /// "If a creature would enter under an opponent's control, it enters under your control
    /// instead": changes under whose control a permanent enters (rule 616.1b).
    EntersUnderControl {
        filter: Option<Filter>,
        /// Whose control the entering permanent would otherwise enter under, relative to the
        /// controller of the effect.
        from: PlayerFilter,
    },
    /// Token creation replacement (e.g. "twice that many tokens instead")
    TokenCreation {
        player: PlayerFilter,
        multiplier: u32,
    },
    /// Life gain replacement (e.g. "gain that much plus 1 instead")
    LifeGain {
        player: PlayerFilter,
        modification: LifeGainModification,
    },
    /// "If one or more counters would be put on a permanent you control, ..." It applies to
    /// counters an effect puts on a permanent, and to counters a permanent enters with
    /// (rule 614.16).
    Counters {
        player: PlayerFilter,
        modification: CounterModification,
    },
    /// "Players can't gain life": an event of this kind never happens, and no replacement or
    /// prevention effect can change it (rule 614.17).
    CantHappen {
        player: PlayerFilter,
        event: ProhibitedEvent,
    },
    /// "If you would pay life while your library has at least that many cards in it, exile that
    /// many cards from the top of your library instead": the life is not paid.
    PayLifeExileTop { player: PlayerFilter },
    /// "You gain life rather than lose life from radiation": the life the rad counters would
    /// make the controller lose is gained instead (rule 729.1a).
    RadiationGain,
    /// Coin flip override (rule 705.3).
    CoinFlip {
        player: PlayerFilter,
        #[serde(default)]
        result: Option<crate::effect::CoinSide>,
        #[serde(default)]
        win: bool,
    },
    /// Die roll modifier offered by a permanent or effect (rule 706.2, 706.2a, 706.2b).
    DieRoll {
        player: PlayerFilter,
        modifier: crate::effect::DieRollModifier,
        #[serde(default)]
        optional: bool,
        #[serde(default)]
        cost: Vec<crate::cost::Cost>,
    },
    /// A permanent tapped for mana produces more of it (rules 106.6a and 106.12b).
    ManaProduction {
        player: PlayerFilter,
        filter: Option<Filter>,
        multiplier: u32,
    },
}

/// A replacement or prevention effect (rules 614-616).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ReplacementEffect {
    /// Rule 614.15: whether this is a self-replacement effect (always applied first).
    pub is_self: bool,
    /// Optional condition required for the replacement to apply.
    #[serde(default)]
    pub condition: Option<Condition>,
    /// The specific replacement effect kind.
    pub kind: ReplacementKind,
}

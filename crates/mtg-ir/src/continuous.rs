use crate::ability::Ability;
use crate::card_type::CardType;
use crate::keyword::KeywordId;
use crate::mana::{Color, ManaCost};
use crate::obj_ref::Value;
use serde::{Deserialize, Serialize};

/// The subtype entry of an object that is every creature type.
pub const ALL_CREATURE_TYPES: &str = "Every creature type";

/// Comprehensive Rules Layer system enumeration (Rule 613).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Layer {
    /// Layer 1: Copiable values.
    Copy,
    /// Layer 2: Control-changing effects.
    Control,
    /// Layer 3: Text-changing effects.
    Text,
    /// Layer 4: Type-changing effects.
    Type,
    /// Layer 5: Color-changing effects.
    Color,
    /// Layer 6: Ability-adding effects, ability-removing effects.
    Ability,
    /// Layer 7a: Characteristic-defining abilities (CDAs) that define power and/or toughness.
    Pt7aCda,
    /// Layer 7b: Effects that set power and/or toughness to a specific value.
    Pt7bSet,
    /// Layer 7c: Effects and counters that modify power and/or toughness.
    Pt7cModify,
    /// Layer 7d: Effects that switch a creature's power and toughness.
    Pt7dSwitch,
    /// Game rules modifications outside Layer 7 (e.g. can't attack, can't block).
    Rules,
}

/// Duration of a continuous effect.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
    ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum EffectDuration {
    /// Lasts until the cleanup step of the current turn (Rule 514.2).
    #[default]
    UntilEndOfTurn,
    /// Lasts until the combat phase ends (rule 500.5a).
    UntilEndOfCombat,
    /// Lasts until the start of the source controller's next turn.
    UntilYourNextTurn,
    /// Static effect: applies for as long as the source object remains on the battlefield.
    WhileSourceOnBattlefield,
    /// Applies until the source permanent leaves the battlefield.
    UntilSourceLeaves,
    /// Indefinite duration (e.g. permanent control change, copy).
    Indefinite,
}

/// A specific continuous modification to an object's characteristics or rules.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ContinuousModification {
    /// Layer 1: Copy effect (Rule 707).
    Copy {
        values: Box<crate::copiable::CopiableValues>,
        #[serde(default)]
        exceptions: Vec<ContinuousModification>,
    },
    /// Layer 2: Changes control of the object.
    ChangeController(usize),
    /// Layer 3: Text-changing effects (Rule 612).
    TextChange { from: String, to: String },
    /// Layer 4: Adds a card type (e.g. "is an artifact in addition to its other types").
    AddType(CardType),
    /// Layer 4: Sets card types (replaces existing types).
    SetType(CardType),
    /// Layer 4: Adds a creature subtype.
    AddSubtype(String),
    /// Layer 4: Sets subtypes (replaces existing subtypes).
    SetSubtype(String),
    /// Layer 4: The object is every creature type (rule 205.3m). It shows in the subtypes as
    /// [`ALL_CREATURE_TYPES`], and a filter for any creature subtype matches it.
    AddAllCreatureTypes,
    /// Layer 5: Adds a color.
    AddColor(Color),
    /// Layer 5: Sets the object's colors.
    SetColors(Vec<Color>),
    /// Layer 6: Adds a keyword ability.
    AddKeyword(KeywordId),
    /// Layer 6: Removes a keyword ability.
    RemoveKeyword(KeywordId),
    /// Layer 6: Adds an ability (e.g. granted triggered or activated ability).
    AddAbility(Box<Ability>),
    /// Layer 6: Causes the object to lose all abilities.
    LoseAllAbilities,
    /// Layer 7a: Characteristic-defining ability defining P/T.
    SetPtCda { power: Value, toughness: Value },
    /// Layer 7b: Sets base power and toughness to specific values.
    SetPt { power: Value, toughness: Value },
    /// Layer 7c: Modifies power and toughness by fixed amounts (+N/+M).
    ModifyPt { power: i32, toughness: i32 },
    /// Layer 7d: Switches power and toughness.
    SwitchPt,
    /// Rules: Object cannot attack.
    CantAttack,
    /// Rules: Object cannot block.
    CantBlock,
    /// Rules: Object cannot be blocked.
    CantBeBlocked,
    /// Rules: Object attacks each combat if able.
    AttacksEachCombatIfAble,
    /// Rules: Reduces mana cost to cast.
    CostReduction(ManaCost),
    /// Rules: Increases mana cost to cast.
    CostIncrease(ManaCost),
    /// Rules: Object cannot be blocked by more than one creature.
    CantBeBlockedByMoreThanOne,
    /// Layer 7c: Power and toughness change by values evaluated while the effect applies, as in
    /// "gets +1/+1 for each Bear you control".
    ModifyPtValue { power: Value, toughness: Value },
    /// Rules: The spell costs this many generic mana less ("costs {X} less to cast, where X is
    /// the greatest power among creatures you control").
    CostReductionGeneric(Value),
    /// Rules: Object does not untap during its controller's untap step (rule 502.3).
    DoesntUntap,
    /// Rules: Its controller may play this many additional lands each turn (rule 305.2).
    AdditionalLandPlays(u32),
    /// Rules: creatures can't attack its controller (and, when `walkers` is set, the
    /// planeswalkers they control) unless their controller pays this much generic mana for each
    /// of them (rules 508.1h to 508.1j).
    AttackTax { generic: u32, walkers: bool },
    /// Rules: creatures can't block unless their controller pays this much generic mana for
    /// each of them (rules 509.1d to 509.1f).
    BlockTax { generic: u32 },
    /// Rules: Object blocks each combat if able (rule 509.1c).
    BlocksEachCombatIfAble,
    /// Rules: Its controller may cast spells of this type from their graveyard, or play
    /// lands from it when the type is land (rules 400.7g and 400.7i).
    MayCastFromGraveyard(CardType),
    /// Rules: Its controller plays with the top card of their library revealed (rule 401.5).
    RevealTopOfLibrary,
    /// Rules: Its controller may cast spells from the top of their library (rule 401.5).
    MayCastFromLibraryTop,
}

impl ContinuousModification {
    /// Returns the Layer in which this modification applies.
    pub fn layer(&self) -> Layer {
        match self {
            Self::Copy { .. } => Layer::Copy,
            Self::ChangeController(_) => Layer::Control,
            Self::TextChange { .. } => Layer::Text,
            Self::AddType(_)
            | Self::SetType(_)
            | Self::AddSubtype(_)
            | Self::SetSubtype(_)
            | Self::AddAllCreatureTypes => Layer::Type,
            Self::AddColor(_) | Self::SetColors(_) => Layer::Color,
            Self::AddKeyword(_)
            | Self::RemoveKeyword(_)
            | Self::AddAbility(_)
            | Self::LoseAllAbilities => Layer::Ability,
            Self::SetPtCda { .. } => Layer::Pt7aCda,
            Self::SetPt { .. } => Layer::Pt7bSet,
            Self::ModifyPt { .. } | Self::ModifyPtValue { .. } => Layer::Pt7cModify,
            Self::SwitchPt => Layer::Pt7dSwitch,
            Self::CantAttack
            | Self::CantBlock
            | Self::CantBeBlocked
            | Self::CantBeBlockedByMoreThanOne
            | Self::AttacksEachCombatIfAble
            | Self::CostReduction(_)
            | Self::CostReductionGeneric(_)
            | Self::CostIncrease(_)
            | Self::DoesntUntap
            | Self::AdditionalLandPlays(_)
            | Self::AttackTax { .. }
            | Self::BlockTax { .. }
            | Self::BlocksEachCombatIfAble
            | Self::MayCastFromGraveyard(_)
            | Self::RevealTopOfLibrary
            | Self::MayCastFromLibraryTop => Layer::Rules,
        }
    }
}

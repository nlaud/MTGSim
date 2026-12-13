use crate::ability::Ability;
use crate::card_type::CardType;
use crate::keyword::KeywordId;
use crate::mana::{Color, ManaCost};
use crate::obj_ref::{CounterKind, Value};
use serde::{Deserialize, Serialize};

/// The subtype entry of an object that is every creature type.
pub const ALL_CREATURE_TYPES: &str = "Every creature type";

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Layer {
    Copy,
    Control,
    Text,
    Type,
    Color,
    Ability,
    Pt7aCda,
    Pt7bSet,
    Pt7cModify,
    Pt7dSwitch,
    Rules,
}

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
    UntilEndOfCombat,
    /// Lasts until the start of the source controller's next turn.
    UntilYourNextTurn,
    WhileSourceOnBattlefield,
    UntilSourceLeaves,
    Indefinite,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ContinuousModification {
    Copy {
        values: Box<crate::copiable::CopiableValues>,
        #[serde(default)]
        exceptions: Vec<ContinuousModification>,
    },
    /// Layer 1: static copy effect whose copiable values are fixed from the chosen object when
    /// the effect first starts to apply (rule 707.2c).
    CopyChosenObject,
    /// Layer 1, inside a copy's exceptions: the modifications only apply if the copy is a
    /// permanent of this type, judged without this exception (rule 707.9f).
    IfCopyHasType {
        card_type: CardType,
        modifications: Vec<ContinuousModification>,
    },
    ChangeController(usize),
    TextChange {
        from: String,
        to: String,
    },
    AddType(CardType),
    SetType(CardType),
    AddSubtype(String),
    SetSubtype(String),
    /// Layer 4: The object is every creature type (rule 205.3m). It shows in the subtypes as
    /// [`ALL_CREATURE_TYPES`], and a filter for any creature subtype matches it.
    AddAllCreatureTypes,
    AddColor(Color),
    SetColors(Vec<Color>),
    ChooseColorBeforeGame,
    AddKeyword(KeywordId),
    RemoveKeyword(KeywordId),
    AddAbility(Box<Ability>),
    LoseAllAbilities,
    /// Layer 6: The object has the abilities of the ability stickers on the other permanents
    /// its controller owns (rule 123.7a).
    HasStickerAbilities,
    SetPtCda {
        power: Value,
        toughness: Value,
    },
    SetPt {
        power: Value,
        toughness: Value,
    },
    ModifyPt {
        power: i32,
        toughness: i32,
    },
    SwitchPt,
    CantAttack,
    CantAttackAlone,
    CantAttackPlayer(crate::obj_ref::PlayerRef),
    CantBlock,
    CantBeBlocked,
    AttacksEachCombatIfAble,
    CostReduction(ManaCost),
    CostIncrease(ManaCost),
    CantBeBlockedByMoreThanOne,
    /// Layer 7c: Power and toughness change by values evaluated while the effect applies, as in
    /// "gets +1/+1 for each Bear you control".
    ModifyPtValue {
        power: Value,
        toughness: Value,
    },
    /// Rules: The spell costs this many generic mana less ("costs {X} less to cast, where X is
    /// the greatest power among creatures you control").
    CostReductionGeneric(Value),
    DoesntUntap,
    AdditionalLandPlays(u32),
    /// Rules: creatures can't attack its controller (and, when `walkers` is set, the
    /// planeswalkers they control) unless their controller pays this much generic mana for each
    /// of them (rules 508.1h to 508.1j).
    AttackTax {
        generic: u32,
        walkers: bool,
    },
    /// Rules: creatures can't block unless their controller pays this much generic mana for
    /// each of them (rules 509.1d to 509.1f).
    BlockTax {
        generic: u32,
    },
    BlocksEachCombatIfAble,
    RevealTopOfLibrary,
    MayCastFromLibraryTop,
    /// Rules: the players in the scope can't cast the spells the filter matches (rule 601.3).
    CantCastSpells(CastScope),
    /// Rules: the controller may cast the spells the filter matches as though they had flash
    /// (rule 601.3b).
    CastAsThoughFlash,
    /// Rules: the spell can be cast only at this time ("Cast this spell only during combat",
    /// rule 604.6). It works from the hand.
    CastOnlyDuring(CastTiming),
    /// Rules: the controller may cast the spells the filter matches from among the face-down
    /// cards they exiled (rule 601.3f).
    CastFromFaceDownExile,
    /// Rules: when the controller casts a spell this way, a delayed triggered ability is
    /// created. Its source is the object with this static ability and its controller is that
    /// object's controller when the spell was cast (rule 603.7g).
    DelayedWhenCastFromFaceDownExile(Box<crate::trigger::TriggeredAbility>),
    /// Rules: the activated abilities of the permanents the filter matches can't be activated
    /// (rule 602.5). `except_mana` leaves their mana abilities alone.
    /// `any_zone` is set when the effect speaks of sources and not of permanents, so it also
    /// stops abilities activated from a hand or a graveyard (rule 113.7).
    CantActivateAbilities {
        except_mana: bool,
        #[serde(default)]
        any_zone: bool,
    },
    /// Rules: the activated abilities of the permanents the filter matches cost this much
    /// generic mana more or less to activate (rules 602.1e and 602.4). A reduction never takes
    /// the mana in the cost below one mana when `floor_one` is set.
    ActivationCostChange {
        generic: u32,
        increase: bool,
        floor_one: bool,
        except_mana: bool,
    },
    /// Rules: a triggered ability of the permanents the filter matches triggers an additional
    /// time when `cause` set it off (rule 603.2d).
    TriggersAdditionalTime {
        cause: TriggerCause,
    },
    /// Rules: loyalty abilities of the permanents the filter matches have an additional loyalty
    /// counter cost `delta` (rules 606.5 and 606.6).
    LoyaltyCostChange {
        delta: i64,
    },
    /// Rules: permanents matching the filter can't enter the battlefield (rules 111.5 and
    /// 608.3e).
    CantEnterBattlefield,
    /// Rules: the controller may spend mana as though it were mana of any type to cast the
    /// spells the filter matches (rule 609.4b). It changes how the cost is paid, not the cost.
    SpendManaAsAnyType,
    /// Layer 3: the object's name becomes this, and it loses any other name (rule 612.8).
    SetName(String),
    /// Layer 3: a word is added to the name after `position` of its words (rule 612.9).
    AddNameWord {
        word: String,
        position: usize,
    },
    /// Layer 3: the object has all names of the nonlegendary creature cards, in addition to its
    /// own (rule 612.7).
    AddAllCreatureNames,
    /// Layer 3: the object's rules text is this text, in place of its own (rule 612.5). The
    /// abilities other effects grant it later stay.
    ReplaceRulesText(Vec<Ability>),
    /// Layer 3: the object has the full text of the card on top of its controller's graveyard,
    /// while that card is a creature card (rule 612.6).
    FullTextOfTopGraveyardCreature,
    /// Rules: the spells the filter matches that the controller casts gain this keyword as they
    /// are cast (rule 610.5). It is a one-shot effect that starts when the spell is cast.
    SpellsCastGainKeyword(KeywordId),
    /// Rules: the controller may cast the spells the filter matches from their graveyard. A
    /// spell cast this way gains the abilities listed, which work on the battlefield and last
    /// until the end of the game (rule 611.3d).
    CastFromGraveyard {
        gains: Vec<Ability>,
    },
    CounterLimit {
        counter: CounterKind,
        max: u32,
    },
    /// Layer 1, inside a copy's exceptions: the permanent enters with these counters on it.
    /// It is not a characteristic, and it is skipped when another copy effect follows
    /// (rule 707.9e).
    EntersWithCounters {
        counter: CounterKind,
        count: Value,
    },
    /// Layer 1, inside a copy's exceptions: the triggered ability written in the same
    /// paragraph as the copy replacement ("When you do, ..."). It triggers once the copy is
    /// made, and not if another copy effect follows (rule 707.9g).
    LinkedTrigger {
        ability: Box<crate::trigger::TriggeredAbility>,
    },
    /// Layer 6: The object can't have this keyword ability: it loses it, and nothing can give it
    /// the ability again (rule 113.11).
    CantHaveKeyword(KeywordId),
    /// Rules: The controller of the source has this keyword as a player ability, as in "You have
    /// hexproof" (rule 113.1b).
    PlayerKeyword(KeywordId),
    CantBeCountered,
    CantBeCopied,
    CastableFromGraveyard,
    /// Rules: Counters can't be put on the object, of one kind or of every kind (rule 113.6i).
    CantHaveCounters(Option<crate::obj_ref::CounterKind>),
    CantGainLife(PlayerScope),
    CantLoseLife(PlayerScope),
    CantDraw(PlayerScope),
    /// Rules: these players can't draw more than one card each turn (rule 121.2b).
    CantDrawMoreThanOne(PlayerScope),
    SpendManaAsAnyColor,
    RevealFirstDraw,
    /// Layer 6: The object loses its activated abilities that have {T} in their cost
    /// ("this creature loses this ability", rule 116.2c).
    LoseTapActivatedAbilities,
    /// Rules: if the controller would put counters on a permanent, of one kind or of every kind,
    /// they put twice that many instead (rule 122.6a says who puts counters on an object as it
    /// enters).
    DoubleCountersYouPut(Option<CounterKind>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CastTiming {
    /// During the caster's own turn.
    YourTurn,
    OpponentsTurn,
    Combat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CastScope {
    /// Every player.
    Players,
    Controller,
    Opponents,
}

/// Which players a rule of a static ability limits, as seen from the controller of its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum PlayerScope {
    You,
    Opponents,
    Everyone,
}

impl ContinuousModification {
    pub fn layer(&self) -> Layer {
        match self {
            Self::Copy { .. }
            | Self::CopyChosenObject
            | Self::IfCopyHasType { .. }
            | Self::EntersWithCounters { .. }
            | Self::LinkedTrigger { .. } => Layer::Copy,
            Self::ChangeController(_) => Layer::Control,
            Self::TextChange { .. }
            | Self::SetName(_)
            | Self::AddNameWord { .. }
            | Self::AddAllCreatureNames
            | Self::ReplaceRulesText(_)
            | Self::FullTextOfTopGraveyardCreature => Layer::Text,
            Self::AddType(_)
            | Self::SetType(_)
            | Self::AddSubtype(_)
            | Self::SetSubtype(_)
            | Self::AddAllCreatureTypes => Layer::Type,
            Self::AddColor(_) | Self::SetColors(_) | Self::ChooseColorBeforeGame => Layer::Color,
            Self::AddKeyword(_)
            | Self::RemoveKeyword(_)
            | Self::CantHaveKeyword(_)
            | Self::AddAbility(_)
            | Self::LoseTapActivatedAbilities
            | Self::HasStickerAbilities
            | Self::LoseAllAbilities => Layer::Ability,
            Self::SetPtCda { .. } => Layer::Pt7aCda,
            Self::SetPt { .. } => Layer::Pt7bSet,
            Self::ModifyPt { .. } | Self::ModifyPtValue { .. } => Layer::Pt7cModify,
            Self::SwitchPt => Layer::Pt7dSwitch,
            Self::CantAttack
            | Self::CantAttackAlone
            | Self::CantAttackPlayer(_)
            | Self::CantBlock
            | Self::CantBeBlocked
            | Self::CantBeBlockedByMoreThanOne
            | Self::AttacksEachCombatIfAble
            | Self::CostReduction(_)
            | Self::CostReductionGeneric(_)
            | Self::CantCastSpells(_)
            | Self::CastAsThoughFlash
            | Self::CastOnlyDuring(_)
            | Self::CastFromFaceDownExile
            | Self::DelayedWhenCastFromFaceDownExile(_)
            | Self::CantActivateAbilities { .. }
            | Self::ActivationCostChange { .. }
            | Self::TriggersAdditionalTime { .. }
            | Self::LoyaltyCostChange { .. }
            | Self::CantEnterBattlefield
            | Self::SpendManaAsAnyType
            | Self::SpellsCastGainKeyword(_)
            | Self::CastFromGraveyard { .. }
            | Self::CostIncrease(_)
            | Self::CounterLimit { .. }
            | Self::DoesntUntap
            | Self::AdditionalLandPlays(_)
            | Self::AttackTax { .. }
            | Self::BlockTax { .. }
            | Self::BlocksEachCombatIfAble
            | Self::RevealTopOfLibrary
            | Self::MayCastFromLibraryTop
            | Self::PlayerKeyword(_)
            | Self::CastableFromGraveyard
            | Self::CantBeCountered
            | Self::CantBeCopied
            | Self::CantHaveCounters(_)
            | Self::DoubleCountersYouPut(_)
            | Self::CantGainLife(_)
            | Self::CantLoseLife(_)
            | Self::CantDraw(_)
            | Self::CantDrawMoreThanOne(_)
            | Self::SpendManaAsAnyColor
            | Self::RevealFirstDraw => Layer::Rules,
        }
    }
}

/// What has to set off a triggered ability for an effect that makes it trigger an additional
/// time (rule 603.2d).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TriggerCause {
    Any,
    Enters(crate::filter::Filter),
    Dies(crate::filter::Filter),
}

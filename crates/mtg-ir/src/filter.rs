use crate::card_type::{CardType, SuperType, is_outlaw};
use crate::mana::Color;
use crate::obj_ref::{Cmp, ObjProperty, ObjRef, Value};
use crate::replacement::ChosenValue;
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TargetController {
    You,
    Opponent,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum SubtypeBatchKind {
    /// Outlaws: Assassin, Mercenary, Pirate, Rogue, Warlock (rule 700.12).
    Outlaw,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Filter {
    SelfRef,
    TriggeredAbility,
    ActivatedAbility,
    AttachedToSelf,
    HasType(CardType),
    HasSupertype(SuperType),
    HasSubtype(String),
    Named(String),
    SubtypeBatch(SubtypeBatchKind),
    Controller(TargetController),
    Owner(TargetController),
    ControlledByPlayer(usize),
    /// Controlled by a player the ability names, as in "target artifact that player controls".
    /// The engine binds it to `ControlledByPlayer` once it knows the player (rule 608.2c).
    ControlledBy(Box<crate::obj_ref::PlayerRef>),
    Color(Color),
    Tapped,
    Attacking,
    Unblocked,
    Blocking,
    BandedWithSource,
    PairedWithSource,
    ConvokedSource,
    CrewedSource,
    SaddledSource,
    TougherThanPower,
    DealtDamageThisTurn,
    /// Has the color the source of this ability chose as it entered (rule 607.2d). It matches
    /// nothing when no color was chosen (rule 607.5a).
    ChosenColor,
    /// Has the card name the source of this ability chose (rules 201.4 and 607.2d).
    ChosenName,
    /// Has the type the source of this ability chose: the creature type or the card type,
    /// whichever it asked for (rules 205.3e and 607.2d).
    ChosenType,
    /// The object is a token the source of this ability created, as in "all tokens created
    /// with this enchantment" (rule 607.2c).
    CreatedWithSource,
    AssimilatedWithSource,
    HauntedBySource,
    PropertyCompare {
        prop: ObjProperty,
        cmp: Cmp,
        value: Box<Value>,
    },
    And(Vec<Filter>),
    Or(Vec<Filter>),
    Not(Box<Filter>),
    SpellCast(Box<Filter>),
    /// A modified permanent: one with a counter, equipped, or enchanted by an Aura its
    /// controller controls (rule 700.9).
    Modified,
    /// A historic permanent: legendary, an artifact, or a Saga (rule 700.6).
    Historic,
    Kicked,
    FaceDown,
    Transformed,
    RingBearer,
    Suspected,
    InChosenSector,
    InSector(#[ts(as = "u8")] crate::sector::Sector),
    Renowned,
    Harnessed,
    Saddled,
    CantBeBeamedUp,
    HasKeyword(crate::keyword::KeywordId),
    HasAdventure,
    HasOmen,
    HasPrepareSpell,
    /// A worthy creature: legendary, not a Villain, and red and/or white (rule 700.16).
    Worthy,
    /// A permanent that was the source of an activated ability this turn (rule 700.10).
    ActivatedThisTurn,
    OwnedByPlayer(usize),
    Token,
    Commander,
    /// A spell or ability with a chosen target that matches the filter ("that targets a
    /// creature you control", rule 115.9b).
    Targets(Box<Filter>),
    /// A spell or ability whose chosen targets all match the filter ("that targets only a
    /// player", rule 115.9c).
    TargetsOnly(Box<Filter>),
    /// A spell or ability for which this many targets were chosen ("with a single target",
    /// rule 115.9a).
    TargetCount(u32),
    Stickered,
    /// The object has the same name as the object the ability is on ("with the same name as
    /// this creature", rule 201.2a). An object with no name has the same name as nothing.
    SameNameAsSelf,
    /// The object has a name and shares none with the object the ability is on ("with a
    /// different name than this creature", rule 201.2c).
    DifferentNameThanSelf,
}

impl Filter {
    pub fn stronger_than_source() -> Self {
        Self::PropertyCompare {
            prop: ObjProperty::Power,
            cmp: Cmp::Greater,
            value: Box::new(Value::Property {
                of: ObjRef::Source,
                prop: ObjProperty::Power,
            }),
        }
    }

    pub fn colorless() -> Self {
        Self::Not(Box::new(Self::Or(
            Color::ALL.into_iter().map(Self::Color).collect(),
        )))
    }

    pub fn multicolored() -> Self {
        Self::Or(
            Color::ALL
                .iter()
                .enumerate()
                .flat_map(|(i, &first)| {
                    Color::ALL[i + 1..].iter().map(move |&second| {
                        Self::And(vec![Self::Color(first), Self::Color(second)])
                    })
                })
                .collect(),
        )
    }

    pub fn monocolored() -> Self {
        Self::And(vec![
            Self::Or(Color::ALL.into_iter().map(Self::Color).collect()),
            Self::Not(Box::new(Self::multicolored())),
        ])
    }

    pub fn with_chosen(&self, chosen: Option<&ChosenValue>) -> Self {
        let all = |filters: &[Filter]| filters.iter().map(|f| f.with_chosen(chosen)).collect();
        match (self, chosen) {
            (Self::And(filters), _) => Self::And(all(filters)),
            (Self::Or(filters), _) => Self::Or(all(filters)),
            (Self::Not(inner), _) => Self::Not(Box::new(inner.with_chosen(chosen))),
            (Self::ChosenColor, Some(ChosenValue::Color { color })) => Self::Color(*color),
            (Self::ChosenType, Some(ChosenValue::CardType { card_type })) => {
                Self::HasType(*card_type)
            }
            (Self::ChosenType, Some(ChosenValue::CreatureType { creature_type })) => {
                Self::HasSubtype(creature_type.clone())
            }
            _ => self.clone(),
        }
    }

    pub fn matches_static(
        &self,
        card_types: &[CardType],
        supertypes: &[SuperType],
        subtypes: &[String],
        colors: &[Color],
        is_tapped: bool,
        is_owned_by_viewer: bool,
    ) -> Option<bool> {
        let judge = |f: &Filter| {
            f.matches_static(
                card_types,
                supertypes,
                subtypes,
                colors,
                is_tapped,
                is_owned_by_viewer,
            )
        };
        match self {
            Self::SelfRef
            | Self::AttachedToSelf
            | Self::TriggeredAbility
            | Self::ActivatedAbility
            | Self::Attacking
            | Self::Unblocked
            | Self::Blocking
            | Self::BandedWithSource
            | Self::PairedWithSource
            | Self::ConvokedSource
            | Self::CrewedSource
            | Self::SaddledSource
            | Self::ChosenColor
            | Self::ChosenName
            | Self::ChosenType
            | Self::CreatedWithSource
            | Self::AssimilatedWithSource
            | Self::HauntedBySource
            | Self::DealtDamageThisTurn
            | Self::Targets(_)
            | Self::TargetsOnly(_)
            | Self::Stickered
            | Self::SameNameAsSelf
            | Self::DifferentNameThanSelf
            | Self::TargetCount(_)
            | Self::ControlledByPlayer(_)
            | Self::ControlledBy(_)
            | Self::Owner(_)
            | Self::OwnedByPlayer(_)
            | Self::Token
            | Self::Commander
            | Self::PropertyCompare { .. }
            | Self::Modified
            | Self::FaceDown
            | Self::Transformed
            | Self::RingBearer
            | Self::Suspected
            | Self::InChosenSector
            | Self::InSector(_)
            | Self::Renowned
            | Self::Harnessed
            | Self::Saddled
            | Self::CantBeBeamedUp
            | Self::TougherThanPower
            | Self::HasKeyword(_)
            | Self::HasAdventure
            | Self::HasOmen
            | Self::HasPrepareSpell
            | Self::Named(_)
            | Self::ActivatedThisTurn => None,
            Self::SpellCast(_) => Some(false),
            Self::HasType(t) => Some(card_types.contains(t)),
            Self::HasSupertype(s) => Some(supertypes.contains(s)),
            Self::HasSubtype(st) => Some(subtypes.iter().any(|s| {
                s.eq_ignore_ascii_case(st)
                    || (s == crate::continuous::ALL_CREATURE_TYPES
                        && crate::card_type::is_creature_type(st))
            })),
            Self::SubtypeBatch(SubtypeBatchKind::Outlaw) => Some(is_outlaw(subtypes)),
            Self::Controller(TargetController::You) => Some(is_owned_by_viewer),
            Self::Controller(TargetController::Opponent) => Some(!is_owned_by_viewer),
            Self::Color(c) => Some(colors.contains(c)),
            Self::Tapped => Some(is_tapped),
            Self::Worthy => Some(
                supertypes.contains(&SuperType::Legendary)
                    && !subtypes.iter().any(|s| s.eq_ignore_ascii_case("Villain"))
                    && (colors.contains(&Color::Red) || colors.contains(&Color::White)),
            ),
            Self::Kicked => None,
            Self::Historic => Some(
                supertypes.contains(&SuperType::Legendary)
                    || card_types.contains(&CardType::Artifact)
                    || subtypes.iter().any(|s| s.eq_ignore_ascii_case("Saga")),
            ),
            Self::And(filters) => {
                let results: Vec<Option<bool>> = filters.iter().map(judge).collect();
                if results.contains(&Some(false)) {
                    Some(false)
                } else if results.contains(&None) {
                    None
                } else {
                    Some(true)
                }
            }
            Self::Or(filters) => {
                let results: Vec<Option<bool>> = filters.iter().map(judge).collect();
                if results.contains(&Some(true)) {
                    Some(true)
                } else if results.contains(&None) {
                    None
                } else {
                    Some(false)
                }
            }
            Self::Not(filter) => judge(filter).map(|matches| !matches),
        }
    }
}

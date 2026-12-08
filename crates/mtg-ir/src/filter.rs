use crate::card_type::{CardType, SuperType, is_outlaw};
use crate::mana::Color;
use crate::obj_ref::{Cmp, ObjProperty, Value};
use crate::replacement::ChosenValue;
use serde::{Deserialize, Serialize};

/// Relative controller specification for targeting and filtering.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TargetController {
    You,
    Opponent,
}

/// Predefined batches of subtypes in the comprehensive rules.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum SubtypeBatchKind {
    /// Outlaws: Assassin, Mercenary, Pirate, Rogue, Warlock (rule 700.12).
    Outlaw,
}

/// Object filter expression.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Filter {
    SelfRef,
    /// An ability on the stack that is a triggered ability (rule 603).
    TriggeredAbility,
    /// An ability on the stack that is an activated ability (rule 602).
    ActivatedAbility,
    AttachedToSelf,
    HasType(CardType),
    HasSupertype(SuperType),
    HasSubtype(String),
    SubtypeBatch(SubtypeBatchKind),
    Controller(TargetController),
    ControlledByPlayer(usize),
    Color(Color),
    Tapped,
    /// The object is attacking.
    Attacking,
    /// The object was dealt damage this turn.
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
    PropertyCompare {
        prop: ObjProperty,
        cmp: Cmp,
        value: Box<Value>,
    },
    And(Vec<Filter>),
    Or(Vec<Filter>),
    Not(Box<Filter>),
    /// A spell cast matching the inner filter (rules 400.7b, 611.3d).
    SpellCast(Box<Filter>),
    /// A modified permanent: one with a counter, equipped, or enchanted by an Aura its
    /// controller controls (rule 700.9).
    Modified,
    /// A historic permanent: legendary, an artifact, or a Saga (rule 700.6).
    Historic,
    /// A face-down permanent (rule 708.2).
    FaceDown,
    /// An object that has the alternative characteristics of an Adventure (rule 716.2a).
    HasAdventure,
    /// An object that has the alternative characteristics of an Omen (rule 721.2a).
    HasOmen,
    /// An object that has the alternative characteristics of a prepare spell (rule 723.2a).
    HasPrepareSpell,
    /// A worthy creature: legendary, not a Villain, and red and/or white (rule 700.16).
    Worthy,
    /// A permanent that was the source of an activated ability this turn (rule 700.10).
    ActivatedThisTurn,
    /// An object whose owner is this player (used for the target of a mutating creature spell,
    /// rule 702.140a).
    OwnedByPlayer(usize),
    /// The object is a token (rule 111.1).
    Token,
    /// The object is a commander (rule 903.3).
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
    /// The object has at least one sticker on it ("stickered", rule 123.4).
    Stickered,
    /// The object has the same name as the object the ability is on ("with the same name as
    /// this creature", rule 201.2a). An object with no name has the same name as nothing.
    SameNameAsSelf,
    /// The object has a name and shares none with the object the ability is on ("with a
    /// different name than this creature", rule 201.2c).
    DifferentNameThanSelf,
}

impl Filter {
    /// This filter with "of the chosen color" and "of the chosen type" replaced by what the
    /// source chose, for an effect that outlives its source (rule 607.2d).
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

    /// Evaluates static characteristics if known.
    pub fn matches_static(
        &self,
        card_types: &[CardType],
        supertypes: &[SuperType],
        subtypes: &[String],
        colors: &[Color],
        is_tapped: bool,
        is_owned_by_viewer: bool,
    ) -> bool {
        match self {
            Self::SelfRef => true,
            Self::AttachedToSelf => true, // Resolved in engine
            Self::TriggeredAbility
            | Self::ActivatedAbility
            | Self::Attacking
            | Self::ChosenColor
            | Self::ChosenName
            | Self::ChosenType
            | Self::CreatedWithSource
            | Self::DealtDamageThisTurn
            | Self::Targets(_)
            | Self::TargetsOnly(_)
            | Self::Stickered
            | Self::SameNameAsSelf
            | Self::DifferentNameThanSelf
            | Self::TargetCount(_) => true, // Resolved in engine
            Self::SpellCast(_) => false,
            Self::HasType(t) => card_types.contains(t),
            Self::HasSupertype(s) => supertypes.contains(s),
            Self::HasSubtype(st) => subtypes
                .iter()
                .any(|s| s.eq_ignore_ascii_case(st) || s == crate::continuous::ALL_CREATURE_TYPES),
            Self::SubtypeBatch(SubtypeBatchKind::Outlaw) => is_outlaw(subtypes),
            Self::Controller(TargetController::You) => is_owned_by_viewer,
            Self::Controller(TargetController::Opponent) => !is_owned_by_viewer,
            Self::ControlledByPlayer(_)
            | Self::OwnedByPlayer(_)
            | Self::Token
            | Self::Commander => true,
            Self::Color(c) => colors.contains(c),
            Self::Tapped => is_tapped,
            Self::PropertyCompare { .. }
            | Self::Modified
            | Self::FaceDown
            | Self::HasAdventure
            | Self::HasOmen
            | Self::HasPrepareSpell
            | Self::ActivatedThisTurn => true, // Resolved in engine
            Self::Worthy => {
                supertypes.contains(&SuperType::Legendary)
                    && !subtypes.iter().any(|s| s.eq_ignore_ascii_case("Villain"))
                    && (colors.contains(&Color::Red) || colors.contains(&Color::White))
            }
            Self::Historic => {
                supertypes.contains(&SuperType::Legendary)
                    || card_types.contains(&CardType::Artifact)
                    || subtypes.iter().any(|s| s.eq_ignore_ascii_case("Saga"))
            }
            Self::And(filters) => filters.iter().all(|f| {
                f.matches_static(
                    card_types,
                    supertypes,
                    subtypes,
                    colors,
                    is_tapped,
                    is_owned_by_viewer,
                )
            }),
            Self::Or(filters) => filters.iter().any(|f| {
                f.matches_static(
                    card_types,
                    supertypes,
                    subtypes,
                    colors,
                    is_tapped,
                    is_owned_by_viewer,
                )
            }),
            Self::Not(filter) => !filter.matches_static(
                card_types,
                supertypes,
                subtypes,
                colors,
                is_tapped,
                is_owned_by_viewer,
            ),
        }
    }
}

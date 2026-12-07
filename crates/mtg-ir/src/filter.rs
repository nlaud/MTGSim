use crate::card_type::{CardType, SuperType, is_outlaw};
use crate::mana::Color;
use crate::obj_ref::{Cmp, ObjProperty, Value};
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
}

impl Filter {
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
            | Self::CreatedWithSource
            | Self::DealtDamageThisTurn => true, // Resolved in engine
            Self::SpellCast(_) => false,
            Self::HasType(t) => card_types.contains(t),
            Self::HasSupertype(s) => supertypes.contains(s),
            Self::HasSubtype(st) => subtypes
                .iter()
                .any(|s| s.eq_ignore_ascii_case(st) || s == crate::continuous::ALL_CREATURE_TYPES),
            Self::SubtypeBatch(SubtypeBatchKind::Outlaw) => is_outlaw(subtypes),
            Self::Controller(TargetController::You) => is_owned_by_viewer,
            Self::Controller(TargetController::Opponent) => !is_owned_by_viewer,
            Self::ControlledByPlayer(_) => true,
            Self::Color(c) => colors.contains(c),
            Self::Tapped => is_tapped,
            Self::PropertyCompare { .. } => true, // Resolved in engine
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

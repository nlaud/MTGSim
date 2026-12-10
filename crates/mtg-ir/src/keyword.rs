use serde::{Deserialize, Serialize};

/// Evergreen keyword abilities (rule 702).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum KeywordId {
    Deathtouch,
    Defender,
    DoubleStrike,
    FirstStrike,
    Flash,
    Flying,
    Haste,
    Hexproof,
    Indestructible,
    Lifelink,
    Menace,
    Reach,
    Shroud,
    Trample,
    Vigilance,
    Fuse,
    StartYourEngines,
    SpaceSculptor,
    ReadAhead,
    /// "This creature enters prepared" (rule 723.3a).
    EntersPrepared,
}

impl KeywordId {
    /// Comprehensive rules reference number for this keyword.
    pub const fn rule_number(self) -> &'static str {
        match self {
            Self::Deathtouch => "702.2",
            Self::Defender => "702.3",
            Self::DoubleStrike => "702.4",
            Self::FirstStrike => "702.7",
            Self::Flash => "702.8",
            Self::Flying => "702.9",
            Self::Haste => "702.10",
            Self::Hexproof => "702.11",
            Self::Indestructible => "702.12",
            Self::Lifelink => "702.15",
            Self::Menace => "702.111",
            Self::Reach => "702.17",
            Self::Shroud => "702.18",
            Self::Trample => "702.19",
            Self::Vigilance => "702.20",
            Self::Fuse => "702.102",
            Self::StartYourEngines => "702.179",
            Self::SpaceSculptor => "702.158",
            Self::ReadAhead => "702.155",
            Self::EntersPrepared => "723.3a",
        }
    }

    /// Canonical lowercase name for parsing and display.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Deathtouch => "deathtouch",
            Self::Defender => "defender",
            Self::DoubleStrike => "double strike",
            Self::FirstStrike => "first strike",
            Self::Flash => "flash",
            Self::Flying => "flying",
            Self::Haste => "haste",
            Self::Hexproof => "hexproof",
            Self::Indestructible => "indestructible",
            Self::Lifelink => "lifelink",
            Self::Menace => "menace",
            Self::Reach => "reach",
            Self::Shroud => "shroud",
            Self::Trample => "trample",
            Self::Vigilance => "vigilance",
            Self::Fuse => "fuse",
            Self::StartYourEngines => "start your engines",
            Self::SpaceSculptor => "space sculptor",
            Self::ReadAhead => "read ahead",
            Self::EntersPrepared => "enters prepared",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        let trimmed = s.trim();
        if trimmed.eq_ignore_ascii_case("deathtouch") {
            Some(Self::Deathtouch)
        } else if trimmed.eq_ignore_ascii_case("defender") {
            Some(Self::Defender)
        } else if trimmed.eq_ignore_ascii_case("double strike") {
            Some(Self::DoubleStrike)
        } else if trimmed.eq_ignore_ascii_case("first strike") {
            Some(Self::FirstStrike)
        } else if trimmed.eq_ignore_ascii_case("flash") {
            Some(Self::Flash)
        } else if trimmed.eq_ignore_ascii_case("flying") {
            Some(Self::Flying)
        } else if trimmed.eq_ignore_ascii_case("haste") {
            Some(Self::Haste)
        } else if trimmed.eq_ignore_ascii_case("hexproof") {
            Some(Self::Hexproof)
        } else if trimmed.eq_ignore_ascii_case("indestructible") {
            Some(Self::Indestructible)
        } else if trimmed.eq_ignore_ascii_case("lifelink") {
            Some(Self::Lifelink)
        } else if trimmed.eq_ignore_ascii_case("menace") {
            Some(Self::Menace)
        } else if trimmed.eq_ignore_ascii_case("reach") {
            Some(Self::Reach)
        } else if trimmed.eq_ignore_ascii_case("shroud") {
            Some(Self::Shroud)
        } else if trimmed.eq_ignore_ascii_case("trample") {
            Some(Self::Trample)
        } else if trimmed.eq_ignore_ascii_case("vigilance") {
            Some(Self::Vigilance)
        } else if trimmed.eq_ignore_ascii_case("fuse") {
            Some(Self::Fuse)
        } else if trimmed.eq_ignore_ascii_case("start your engines") {
            Some(Self::StartYourEngines)
        } else if trimmed.eq_ignore_ascii_case("space sculptor") {
            Some(Self::SpaceSculptor)
        } else if trimmed.eq_ignore_ascii_case("read ahead") {
            Some(Self::ReadAhead)
        } else {
            None
        }
    }
}

/// Returns true if the string is a recognized deck-building keyword or ability prefix (rule 702.124, rule 702.139).
pub fn is_deckbuilding_keyword(s: &str) -> bool {
    let lower = s.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "partner"
            | "companion"
            | "choose a background"
            | "doctor's companion"
            | "friends forever"
            | "character select"
    )
}

use crate::mana::Color;
use serde::{Deserialize, Serialize};

pub const MAX_SPEED: u32 = 4;

/// A number the game works out about a player, such as devotion or the size of the party.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum PlayerStat {
    /// The mana symbols of these colors among the mana costs of the permanents the player
    /// controls (rule 700.5).
    Devotion(Vec<Color>),
    /// The creatures in the player's party, from zero to four (rule 700.8).
    PartySize,
    /// The permanent cards put into the player's graveyard from anywhere this turn (rule 700.11).
    DescendedThisTurn,
    /// The spells and abilities the player chose modes for this turn (rule 700.17).
    DilemmasFacedThisTurn,
    /// The crimes the player committed this turn (rule 700.13).
    CrimesCommittedThisTurn,
    ExhaustAbilitiesActivatedThisTurn,
    NonlandLeftOrWarpedThisTurn,
    /// The mana the player spent to cast spells this turn (rule 700.14).
    ManaSpentOnSpellsThisTurn,
    DamageToOpponentsThisTurn,
    /// The player's speed, zero when they have none (rule 702.179f).
    Speed,
    /// One when the player is the monarch, else zero (rule 726.1).
    Monarch,
    /// One when the player has the initiative, else zero (rule 727.1).
    Initiative,
    CitysBlessing,
    EnduringStory,
    ItIsDay,
    ItIsNight,
    LifeLostThisTurn,
    /// The rad counters the player has (rule 729.1).
    RadCounters,
}

//! Magic: The Gathering deck format rules, legality definitions, and copy limits.

use crate::decklist::DeckSection;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum FormatKey {
    Standard,
    Pioneer,
    Modern,
    Legacy,
    Vintage,
    Pauper,
    Commander,
    Freeform,
}

impl FormatKey {
    pub fn all() -> &'static [FormatKey] {
        &[
            FormatKey::Standard,
            FormatKey::Pioneer,
            FormatKey::Modern,
            FormatKey::Legacy,
            FormatKey::Vintage,
            FormatKey::Pauper,
            FormatKey::Commander,
            FormatKey::Freeform,
        ]
    }

    pub fn from_str_key(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "standard" => Some(FormatKey::Standard),
            "pioneer" => Some(FormatKey::Pioneer),
            "modern" => Some(FormatKey::Modern),
            "legacy" => Some(FormatKey::Legacy),
            "vintage" => Some(FormatKey::Vintage),
            "pauper" => Some(FormatKey::Pauper),
            "commander" => Some(FormatKey::Commander),
            "freeform" => Some(FormatKey::Freeform),
            _ => None,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            FormatKey::Standard => "Standard",
            FormatKey::Pioneer => "Pioneer",
            FormatKey::Modern => "Modern",
            FormatKey::Legacy => "Legacy",
            FormatKey::Vintage => "Vintage",
            FormatKey::Pauper => "Pauper",
            FormatKey::Commander => "Commander",
            FormatKey::Freeform => "Freeform",
        }
    }

    pub fn scryfall_key(&self) -> Option<&'static str> {
        match self {
            FormatKey::Standard => Some("standard"),
            FormatKey::Pioneer => Some("pioneer"),
            FormatKey::Modern => Some("modern"),
            FormatKey::Legacy => Some("legacy"),
            FormatKey::Vintage => Some("vintage"),
            FormatKey::Pauper => Some("pauper"),
            FormatKey::Commander => Some("commander"),
            FormatKey::Freeform => None,
        }
    }

    pub fn min_deck_size(&self) -> u32 {
        match self {
            FormatKey::Standard
            | FormatKey::Pioneer
            | FormatKey::Modern
            | FormatKey::Legacy
            | FormatKey::Vintage
            | FormatKey::Pauper => 60,
            FormatKey::Commander => 100,
            FormatKey::Freeform => 0,
        }
    }

    pub fn max_deck_size(&self) -> Option<u32> {
        match self {
            FormatKey::Commander => Some(100),
            _ => None,
        }
    }

    pub fn max_sideboard_size(&self) -> Option<u32> {
        match self {
            FormatKey::Standard
            | FormatKey::Pioneer
            | FormatKey::Modern
            | FormatKey::Legacy
            | FormatKey::Vintage
            | FormatKey::Pauper => Some(15),
            FormatKey::Commander => Some(0),
            FormatKey::Freeform => None,
        }
    }

    pub fn default_copy_limit(&self) -> Option<u32> {
        match self {
            FormatKey::Standard
            | FormatKey::Pioneer
            | FormatKey::Modern
            | FormatKey::Legacy
            | FormatKey::Vintage
            | FormatKey::Pauper => Some(4),
            FormatKey::Commander => Some(1),
            FormatKey::Freeform => None,
        }
    }

    pub fn allows_section(&self, section: DeckSection) -> bool {
        match self {
            FormatKey::Standard
            | FormatKey::Pioneer
            | FormatKey::Modern
            | FormatKey::Legacy
            | FormatKey::Vintage
            | FormatKey::Pauper => matches!(
                section,
                DeckSection::Deck | DeckSection::Sideboard | DeckSection::Companion
            ),
            FormatKey::Commander => matches!(section, DeckSection::Deck | DeckSection::Commander),
            FormatKey::Freeform => true,
        }
    }
}

/// Computes the copy limit for a card in a given format, applying basic land
/// and Oracle text overrides.
pub fn card_copy_limit(
    format: FormatKey,
    _card_name: &str,
    type_line: &str,
    oracle_text: &str,
    is_restricted: bool,
) -> Option<u32> {
    if format == FormatKey::Freeform {
        return None;
    }

    // Basic lands are exempt from copy limits (rules 100.2a, 903.5b)
    if type_line.split_whitespace().any(|word| word == "Basic") {
        return None;
    }

    let lower = oracle_text.to_lowercase();

    // Check "a deck can have any number of cards named"
    if lower.contains("a deck can have any number of cards named") {
        return None;
    }

    // Check "a deck can have up to <number> cards named"
    if let Some(pos) = lower.find("a deck can have up to ") {
        let after = &lower[pos + "a deck can have up to ".len()..];
        if let Some(end) = after.find(" cards named") {
            let num_str = after[..end].trim();
            if let Some(limit) = parse_number(num_str) {
                return Some(limit);
            }
        }
    }

    // Vintage restricted check
    if format == FormatKey::Vintage && is_restricted {
        return Some(1);
    }

    format.default_copy_limit()
}

fn parse_number(s: &str) -> Option<u32> {
    if let Ok(n) = s.parse::<u32>() {
        return Some(n);
    }
    match s {
        "one" => Some(1),
        "two" => Some(2),
        "three" => Some(3),
        "four" => Some(4),
        "five" => Some(5),
        "six" => Some(6),
        "seven" => Some(7),
        "eight" => Some(8),
        "nine" => Some(9),
        "ten" => Some(10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_attributes() {
        assert_eq!(FormatKey::Modern.min_deck_size(), 60);
        assert_eq!(FormatKey::Modern.max_sideboard_size(), Some(15));
        assert_eq!(FormatKey::Modern.default_copy_limit(), Some(4));
        assert!(FormatKey::Modern.allows_section(DeckSection::Deck));
        assert!(FormatKey::Modern.allows_section(DeckSection::Sideboard));
        assert!(!FormatKey::Modern.allows_section(DeckSection::Commander));

        assert_eq!(FormatKey::Commander.min_deck_size(), 100);
        assert_eq!(FormatKey::Commander.max_deck_size(), Some(100));
        assert_eq!(FormatKey::Commander.max_sideboard_size(), Some(0));
        assert_eq!(FormatKey::Commander.default_copy_limit(), Some(1));
    }

    #[test]
    fn test_copy_limit_overrides() {
        // Basic land is unlimited
        assert_eq!(
            card_copy_limit(
                FormatKey::Modern,
                "Synthetic Plains",
                "Basic Land - Synthetic Plains",
                "",
                false
            ),
            None
        );

        // A card that allows any number of copies
        assert_eq!(
            card_copy_limit(
                FormatKey::Modern,
                "Synthetic Relentless Rat",
                "Creature - Rat",
                "A deck can have any number of cards named Synthetic Relentless Rat.",
                false
            ),
            None
        );

        // A card that sets its own copy limit
        assert_eq!(
            card_copy_limit(
                FormatKey::Modern,
                "Synthetic Seven Apostles",
                "Creature - Cleric",
                "A deck can have up to seven cards named Synthetic Seven Apostles.",
                false
            ),
            Some(7)
        );

        // Vintage restricted
        assert_eq!(
            card_copy_limit(
                FormatKey::Vintage,
                "Synthetic Restricted Lotus",
                "Artifact",
                "{T}, Sacrifice Synthetic Restricted Lotus: Add three synthetic mana.",
                true
            ),
            Some(1)
        );
    }
}

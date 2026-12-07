//! Magic: The Gathering deck format rules, legality definitions, and copy limits.

use crate::decklist::DeckSection;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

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
    Brawl,
    Freeform,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Format {
    pub key: FormatKey,
    pub game: mtg_core::FormatConfig,
    pub players: RangeInclusive<usize>,
    pub deck: DeckRules,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DeckRules {
    pub min_size: u32,
    pub max_size: Option<u32>,
    pub copy_limit: Option<u32>,
    pub sideboard_max: Option<u32>,
    pub legality_key: Option<&'static str>,
    pub commander: Option<CommanderDeckRules>,
}

impl DeckRules {
    pub fn allows_section(&self, section: DeckSection) -> bool {
        match section {
            DeckSection::Deck => true,
            DeckSection::Sideboard => self.sideboard_max.is_none_or(|max| max > 0),
            DeckSection::Commander => self.commander.is_some() || self.min_size == 0,
            DeckSection::Companion => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CommanderDeckRules {
    pub count_includes_commander: bool,
    pub allow_planeswalker_commander: bool,
    pub colorless_commander_basics: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct FormatInfo {
    pub key: FormatKey,
    pub display_name: String,
    pub min_players: usize,
    pub max_players: usize,
    pub starting_life: u32,
    pub deck: DeckRules,
}

impl Format {
    pub fn info(&self) -> FormatInfo {
        FormatInfo {
            key: self.key,
            display_name: self.key.display_name().to_string(),
            min_players: *self.players.start(),
            max_players: *self.players.end(),
            starting_life: self.game.starting_life.to_usize().unwrap_or(20) as u32,
            deck: self.deck.clone(),
        }
    }
}

impl FormatInfo {
    pub fn all() -> Vec<FormatInfo> {
        FormatKey::all().iter().map(|k| k.info()).collect()
    }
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
            FormatKey::Brawl,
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
            "brawl" => Some(FormatKey::Brawl),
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
            FormatKey::Brawl => "Brawl",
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
            FormatKey::Brawl => Some("brawl"),
            FormatKey::Freeform => None,
        }
    }

    pub fn format(&self, players: usize) -> Format {
        match self {
            FormatKey::Commander => Format {
                key: *self,
                game: mtg_core::FormatConfig {
                    starting_life: mtg_core::Qty::from(40),
                    starting_hand_size: 7,
                    max_hand_size: 7,
                    player_count: players,
                    free_mulligan: mtg_core::FreeMulligan::Multiplayer,
                    attack_multiple_players: true,
                    commander: Some(mtg_core::CommanderRules::default()),
                    random_seating: false,
                },
                players: 2..=6,
                deck: DeckRules {
                    min_size: 100,
                    max_size: Some(100),
                    copy_limit: Some(1),
                    sideboard_max: Some(0),
                    legality_key: Some("commander"),
                    commander: Some(CommanderDeckRules {
                        count_includes_commander: true,
                        allow_planeswalker_commander: false,
                        colorless_commander_basics: false,
                    }),
                },
            },
            FormatKey::Brawl => Format {
                key: *self,
                game: mtg_core::FormatConfig {
                    starting_life: mtg_core::Qty::from(if players > 2 { 30 } else { 25 }),
                    starting_hand_size: 7,
                    max_hand_size: 7,
                    player_count: players,
                    free_mulligan: mtg_core::FreeMulligan::Always,
                    attack_multiple_players: true,
                    commander: Some(mtg_core::CommanderRules {
                        tax_per_cast: mtg_core::Qty::from(2),
                        damage_to_lose: None,
                    }),
                    random_seating: false,
                },
                players: 2..=6,
                deck: DeckRules {
                    min_size: 60,
                    max_size: Some(60),
                    copy_limit: Some(1),
                    sideboard_max: Some(0),
                    legality_key: Some("brawl"),
                    commander: Some(CommanderDeckRules {
                        count_includes_commander: true,
                        allow_planeswalker_commander: true,
                        colorless_commander_basics: true,
                    }),
                },
            },
            FormatKey::Standard
            | FormatKey::Pioneer
            | FormatKey::Modern
            | FormatKey::Legacy
            | FormatKey::Vintage
            | FormatKey::Pauper => Format {
                key: *self,
                game: mtg_core::FormatConfig {
                    starting_life: mtg_core::Qty::from(20),
                    starting_hand_size: 7,
                    max_hand_size: 7,
                    player_count: players,
                    free_mulligan: mtg_core::FreeMulligan::Multiplayer,
                    attack_multiple_players: true,
                    commander: None,
                    random_seating: false,
                },
                players: 2..=6,
                deck: DeckRules {
                    min_size: 60,
                    max_size: None,
                    copy_limit: Some(4),
                    sideboard_max: Some(15),
                    legality_key: self.scryfall_key(),
                    commander: None,
                },
            },
            FormatKey::Freeform => Format {
                key: *self,
                game: mtg_core::FormatConfig {
                    starting_life: mtg_core::Qty::from(20),
                    starting_hand_size: 7,
                    max_hand_size: 7,
                    player_count: players,
                    free_mulligan: mtg_core::FreeMulligan::Multiplayer,
                    attack_multiple_players: true,
                    commander: None,
                    random_seating: false,
                },
                players: 1..=8,
                deck: DeckRules {
                    min_size: 0,
                    max_size: None,
                    copy_limit: None,
                    sideboard_max: None,
                    legality_key: None,
                    commander: None,
                },
            },
        }
    }

    pub fn min_deck_size(&self) -> u32 {
        self.format(2).deck.min_size
    }

    pub fn max_deck_size(&self) -> Option<u32> {
        self.format(2).deck.max_size
    }

    pub fn max_sideboard_size(&self) -> Option<u32> {
        self.format(2).deck.sideboard_max
    }

    pub fn default_copy_limit(&self) -> Option<u32> {
        self.format(2).deck.copy_limit
    }

    pub fn allows_section(&self, section: DeckSection) -> bool {
        self.format(2).deck.allows_section(section)
    }

    pub fn info(&self) -> FormatInfo {
        self.format(if *self == FormatKey::Commander { 4 } else { 2 })
            .info()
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
        assert!(FormatKey::Modern.allows_section(DeckSection::Companion));
        assert!(!FormatKey::Modern.allows_section(DeckSection::Commander));

        assert_eq!(FormatKey::Commander.min_deck_size(), 100);
        assert_eq!(FormatKey::Commander.max_deck_size(), Some(100));
        assert_eq!(FormatKey::Commander.max_sideboard_size(), Some(0));
        assert_eq!(FormatKey::Commander.default_copy_limit(), Some(1));
        assert!(FormatKey::Commander.allows_section(DeckSection::Deck));
        assert!(FormatKey::Commander.allows_section(DeckSection::Commander));
        assert!(FormatKey::Commander.allows_section(DeckSection::Companion));
        assert!(!FormatKey::Commander.allows_section(DeckSection::Sideboard));

        assert_eq!(FormatKey::Brawl.min_deck_size(), 60);
        assert_eq!(FormatKey::Brawl.max_deck_size(), Some(60));
        assert_eq!(FormatKey::Brawl.max_sideboard_size(), Some(0));
        assert_eq!(FormatKey::Brawl.default_copy_limit(), Some(1));
        assert!(FormatKey::Brawl.allows_section(DeckSection::Deck));
        assert!(FormatKey::Brawl.allows_section(DeckSection::Commander));
        assert!(FormatKey::Brawl.allows_section(DeckSection::Companion));
        assert!(!FormatKey::Brawl.allows_section(DeckSection::Sideboard));
    }

    #[test]
    fn test_format_presets() {
        let cmd = FormatKey::Commander.format(4);
        assert_eq!(cmd.game.starting_life, mtg_core::Qty::from(40));
        assert_eq!(cmd.players, 2..=6);
        assert_eq!(cmd.deck.min_size, 100);
        assert_eq!(cmd.deck.copy_limit, Some(1));
        assert!(cmd.deck.commander.is_some());
        let cmd_rules = cmd.deck.commander.unwrap();
        assert!(cmd_rules.count_includes_commander);
        assert!(!cmd_rules.allow_planeswalker_commander);

        let brawl_2p = FormatKey::Brawl.format(2);
        assert_eq!(brawl_2p.game.starting_life, mtg_core::Qty::from(25));
        assert_eq!(brawl_2p.game.free_mulligan, mtg_core::FreeMulligan::Always);
        assert_eq!(brawl_2p.game.commander.unwrap().damage_to_lose, None);

        let brawl_3p = FormatKey::Brawl.format(3);
        assert_eq!(brawl_3p.game.starting_life, mtg_core::Qty::from(30));

        let modern = FormatKey::Modern.format(2);
        assert_eq!(modern.game.starting_life, mtg_core::Qty::from(20));
        assert_eq!(modern.deck.min_size, 60);
        assert_eq!(modern.deck.sideboard_max, Some(15));
        assert_eq!(modern.deck.copy_limit, Some(4));
        assert!(modern.deck.commander.is_none());

        let freeform = FormatKey::Freeform.format(2);
        assert_eq!(freeform.deck.min_size, 0);
        assert_eq!(freeform.deck.copy_limit, None);
        assert_eq!(freeform.deck.sideboard_max, None);
    }

    #[test]
    fn test_format_info_serialization() {
        let info = FormatKey::Commander.info();
        assert_eq!(info.key, FormatKey::Commander);
        assert_eq!(info.display_name, "Commander");
        assert_eq!(info.starting_life, 40);
        assert_eq!((info.min_players, info.max_players), (2, 6));
        assert_eq!(info.min_players, 2);
        assert_eq!(info.max_players, 6);

        let all_infos = FormatInfo::all();
        assert_eq!(all_infos.len(), FormatKey::all().len());

        let json = serde_json::to_string(&info).expect("serialize FormatInfo");
        assert!(json.contains("\"key\":\"commander\""));
        assert!(json.contains("\"displayName\":\"Commander\""));
        assert!(json.contains("\"startingLife\":40"));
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

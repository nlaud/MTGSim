use crate::error::ParseError;
use mtg_ir::card_type::{CardType, SuperType};

/// Result of parsing a type line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTypeLine {
    pub supertypes: Vec<SuperType>,
    pub card_types: Vec<CardType>,
    pub subtypes: Vec<String>,
}

/// Parses a type line string into supertypes, card types, and subtypes.
pub fn parse_type_line(input: &str) -> Result<ParsedTypeLine, ParseError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ParseError::InvalidTypeLine("Empty type line".to_string()));
    }

    // Split on plain dash or unicode em dash (\u{2014}) without writing em dash literal
    let parts: Vec<&str> = trimmed.split(['-', '\u{2014}']).collect();
    let left = parts[0].trim();
    let right = parts.get(1).map(|s| s.trim());

    let mut supertypes = Vec::new();
    let mut card_types = Vec::new();

    for word in left.split_whitespace() {
        let word_clean = word.trim();
        if word_clean.eq_ignore_ascii_case("basic") {
            supertypes.push(SuperType::Basic);
        } else if word_clean.eq_ignore_ascii_case("legendary") {
            supertypes.push(SuperType::Legendary);
        } else if word_clean.eq_ignore_ascii_case("snow") {
            supertypes.push(SuperType::Snow);
        } else if word_clean.eq_ignore_ascii_case("world") {
            supertypes.push(SuperType::World);
        } else if word_clean.eq_ignore_ascii_case("land") {
            card_types.push(CardType::Land);
        } else if word_clean.eq_ignore_ascii_case("creature") {
            card_types.push(CardType::Creature);
        } else if word_clean.eq_ignore_ascii_case("artifact") {
            card_types.push(CardType::Artifact);
        } else if word_clean.eq_ignore_ascii_case("enchantment") {
            card_types.push(CardType::Enchantment);
        } else if word_clean.eq_ignore_ascii_case("planeswalker") {
            card_types.push(CardType::Planeswalker);
        } else if word_clean.eq_ignore_ascii_case("instant") {
            card_types.push(CardType::Instant);
        } else if word_clean.eq_ignore_ascii_case("sorcery") {
            card_types.push(CardType::Sorcery);
        } else if word_clean.eq_ignore_ascii_case("battle") {
            card_types.push(CardType::Battle);
        } else if word_clean.eq_ignore_ascii_case("kindred")
            || word_clean.eq_ignore_ascii_case("tribal")
        {
            card_types.push(CardType::Kindred);
        } else if word_clean.eq_ignore_ascii_case("dungeon") {
            card_types.push(CardType::Dungeon);
        }
    }

    if card_types.is_empty() {
        return Err(ParseError::InvalidTypeLine(format!(
            "No recognized card type in '{left}'"
        )));
    }

    let is_creature_or_kindred =
        card_types.contains(&CardType::Creature) || card_types.contains(&CardType::Kindred);
    let mut subtypes = Vec::new();
    if let Some(sub_str) = right {
        for word in sub_str.split_whitespace() {
            let clean = word.trim_matches(|c: char| !c.is_alphanumeric());
            if clean.is_empty() {
                continue;
            }
            // "Time Lord" is the one creature type of two words (rule 205.3m).
            if clean.eq_ignore_ascii_case("lord")
                && subtypes.last().is_some_and(|last| last == "Time")
            {
                subtypes.pop();
                crate::registry::register_subtype("Time Lord");
                if is_creature_or_kindred {
                    crate::registry::register_creature_subtype("Time Lord");
                }
                subtypes.push("Time Lord".to_string());
                continue;
            }
            crate::registry::register_subtype(clean);
            if is_creature_or_kindred {
                crate::registry::register_creature_subtype(clean);
            }
            subtypes.push(clean.to_string());
        }
    }

    Ok(ParsedTypeLine {
        supertypes,
        card_types,
        subtypes,
    })
}

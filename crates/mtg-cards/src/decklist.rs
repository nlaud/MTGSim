//! Pure decklist parser with line-by-line error tracking.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum DeckSection {
    #[default]
    Deck,
    Sideboard,
    Commander,
    Companion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DecklistEntry {
    pub line_number: usize,
    pub section: DeckSection,
    pub quantity: u32,
    pub name: String,
    pub set: Option<String>,
    pub collector_number: Option<String>,
    /// The colors circled for the card, as letters such as "WB", written as `[WB]` after the
    /// name (rule 207.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub circled: Option<String>,
    pub raw_line: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct LineError {
    pub line_number: usize,
    pub raw_line: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ParsedDecklist {
    pub suggested_name: Option<String>,
    pub entries: Vec<DecklistEntry>,
    pub errors: Vec<LineError>,
}

/// Parses raw decklist text into entries, headers, comments, and line errors.
pub fn parse_decklist(input: &str) -> ParsedDecklist {
    let mut entries = Vec::new();
    let mut errors = Vec::new();
    let mut suggested_name = None;

    let mut current_section = DeckSection::Deck;
    let mut in_about_section = false;

    for (idx, line) in input.lines().enumerate() {
        let line_number = idx + 1;
        let trimmed = line.trim();

        // 1. Blank line: preserve current section, reset about section
        if trimmed.is_empty() {
            in_about_section = false;
            continue;
        }

        // 2. Comments starting with # or //
        if trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }

        // 3. Arena About header
        if trimmed.eq_ignore_ascii_case("about") || trimmed.eq_ignore_ascii_case("about:") {
            in_about_section = true;
            continue;
        }

        if in_about_section {
            if let Some(rest) = trimmed.strip_prefix("Name ") {
                suggested_name = Some(rest.trim().to_string());
                in_about_section = false;
                continue;
            } else if let Some(rest) = trimmed.strip_prefix("name ") {
                suggested_name = Some(rest.trim().to_string());
                in_about_section = false;
                continue;
            }
        }

        // 4. Section headers
        let header_candidate = trimmed.trim_end_matches(':').trim();
        if header_candidate.eq_ignore_ascii_case("deck") {
            current_section = DeckSection::Deck;
            continue;
        } else if header_candidate.eq_ignore_ascii_case("sideboard") {
            current_section = DeckSection::Sideboard;
            continue;
        } else if header_candidate.eq_ignore_ascii_case("commander") {
            current_section = DeckSection::Commander;
            continue;
        } else if header_candidate.eq_ignore_ascii_case("companion") {
            current_section = DeckSection::Companion;
            continue;
        }

        // 5. Line with SB: prefix
        let (line_section, card_line_text) = if let Some(rest) = trimmed.strip_prefix("SB:") {
            (DeckSection::Sideboard, rest.trim())
        } else if let Some(rest) = trimmed.strip_prefix("sb:") {
            (DeckSection::Sideboard, rest.trim())
        } else {
            (current_section, trimmed)
        };

        // 6. Parse card line: [qty[x]] <card name> [(SET) NUM]
        let (card_line_text, circled) = split_circled(card_line_text);
        match parse_card_line(card_line_text) {
            Some((quantity, name, set, collector_number)) => {
                entries.push(DecklistEntry {
                    line_number,
                    section: line_section,
                    quantity,
                    name,
                    set,
                    collector_number,
                    circled,
                    raw_line: line.to_string(),
                });
            }
            None => {
                errors.push(LineError {
                    line_number,
                    raw_line: line.to_string(),
                    message: format!("Could not parse line: '{trimmed}'"),
                });
            }
        }
    }

    ParsedDecklist {
        suggested_name,
        entries,
        errors,
    }
}

/// Splits a trailing `[WB]` token, the colors circled for the card, off a card line.
fn split_circled(text: &str) -> (&str, Option<String>) {
    let Some(open) = text.rfind('[') else {
        return (text, None);
    };
    let tail = &text[open..];
    let letters = tail.trim_start_matches('[').trim_end_matches(']');
    let valid = tail.ends_with(']')
        && !letters.is_empty()
        && letters.len() <= 5
        && letters.chars().all(|c| "WUBRGwubrg".contains(c));
    if !valid {
        return (text, None);
    }
    (text[..open].trim_end(), Some(letters.to_ascii_uppercase()))
}

fn parse_card_line(text: &str) -> Option<(u32, String, Option<String>, Option<String>)> {
    if text.is_empty() {
        return None;
    }

    let mut parts: Vec<&str> = text.split_whitespace().collect();
    if parts.is_empty() {
        return None;
    }

    // Check leading quantity: e.g. "4", "4x", "4X"
    let mut quantity = 1u32;
    let first = parts[0];
    let qty_str = first.trim_end_matches(['x', 'X']);
    if let Ok(q) = qty_str.parse::<u32>()
        && q > 0
    {
        quantity = q;
        parts.remove(0);
    }

    if parts.is_empty() {
        return None;
    }

    // Check trailing Arena set and collector number: e.g. "(M10) 146"
    let mut set = None;
    let mut collector_number = None;

    if parts.len() >= 2 {
        let last = parts[parts.len() - 1];
        let second_last = parts[parts.len() - 2];
        if second_last.starts_with('(') && second_last.ends_with(')') {
            let set_candidate = &second_last[1..second_last.len() - 1];
            if !set_candidate.is_empty() && !last.is_empty() {
                set = Some(set_candidate.to_lowercase());
                collector_number = Some(last.to_string());
                parts.pop();
                parts.pop();
            }
        }
    }

    if parts.is_empty() {
        return None;
    }

    let name = parts.join(" ");
    Some((quantity, name, set, collector_number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_plain_lines() {
        let text = "4 Synthetic Bear\n1x Synthetic Goblin\nSynthetic Plains";
        let parsed = parse_decklist(text);
        assert_eq!(parsed.entries.len(), 3);
        assert_eq!(parsed.entries[0].quantity, 4);
        assert_eq!(parsed.entries[0].name, "Synthetic Bear");
        assert_eq!(parsed.entries[1].quantity, 1);
        assert_eq!(parsed.entries[1].name, "Synthetic Goblin");
        assert_eq!(parsed.entries[2].quantity, 1);
        assert_eq!(parsed.entries[2].name, "Synthetic Plains");
    }

    #[test]
    fn test_parse_arena_lines() {
        let text = "4 Card Name (M10) 146\n2 Another Card (neo) 25";
        let parsed = parse_decklist(text);
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[0].name, "Card Name");
        assert_eq!(parsed.entries[0].set.as_deref(), Some("m10"));
        assert_eq!(parsed.entries[0].collector_number.as_deref(), Some("146"));
        assert_eq!(parsed.entries[1].name, "Another Card");
        assert_eq!(parsed.entries[1].set.as_deref(), Some("neo"));
        assert_eq!(parsed.entries[1].collector_number.as_deref(), Some("25"));
    }

    #[test]
    fn test_sections_and_sideboard_prefix() {
        let text = "Commander\n1 Synthetic Bear\nDeck\n30 Synthetic Plains\nSideboard:\n2 Synthetic Goblin\nSB: 1 Synthetic Relentless Rat";
        let parsed = parse_decklist(text);
        assert_eq!(parsed.entries.len(), 4);
        assert_eq!(parsed.entries[0].section, DeckSection::Commander);
        assert_eq!(parsed.entries[1].section, DeckSection::Deck);
        assert_eq!(parsed.entries[2].section, DeckSection::Sideboard);
        assert_eq!(parsed.entries[3].section, DeckSection::Sideboard);
    }

    #[test]
    fn test_comments_and_about_header() {
        let text = "About\nName Synthetic Aggro\n# This is a comment\n// Another comment\n4 Synthetic Bear";
        let parsed = parse_decklist(text);
        assert_eq!(parsed.suggested_name.as_deref(), Some("Synthetic Aggro"));
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].name, "Synthetic Bear");
    }

    #[test]
    fn test_circled_colors_suffix() {
        let parsed = parse_decklist(
            "1 Test Spires [wb]
2 Test Bear [Q]
",
        );
        assert_eq!(parsed.entries[0].name, "Test Spires");
        assert_eq!(parsed.entries[0].circled.as_deref(), Some("WB"));
        assert_eq!(parsed.entries[1].circled, None);
    }
}

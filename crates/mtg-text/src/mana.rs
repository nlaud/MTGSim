//! Parser for mana cost strings.

use crate::error::ParseError;
use mtg_ir::mana::{ManaColor, ManaCost};

/// Parses a mana cost string such as "{2}{G}{G}{G}", "{1}{R/G}", "{X}{R}" into a `ManaCost`.
pub fn parse_mana_cost(input: &str) -> Result<Option<ManaCost>, ParseError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let mut cost = ManaCost::default();
    let mut chars = trimmed.chars().peekable();

    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if c != '{' {
            return Err(ParseError::UnsupportedMana(format!(
                "Unexpected character: {c}"
            )));
        }

        let mut sym = String::new();
        let mut closed = false;
        for sc in chars.by_ref() {
            if sc == '}' {
                closed = true;
                break;
            }
            sym.push(sc);
        }

        if !closed {
            return Err(ParseError::UnsupportedMana(
                "Unclosed mana symbol '{'".to_string(),
            ));
        }

        let sym_upper = sym.to_ascii_uppercase();
        if let Ok(generic) = sym_upper.parse::<u32>() {
            cost.generic += generic;
        } else if sym_upper == "X" {
            cost.x += 1;
        } else if sym_upper.contains('/') {
            let parts: Vec<&str> = sym_upper.split('/').collect();
            if parts.len() == 2 && parts[1] == "P" {
                match parse_mana_symbol_color(parts[0]) {
                    Some(c) if c != ManaColor::Colorless => cost.phyrexian.push(c),
                    _ => return Err(ParseError::UnsupportedMana(sym_upper)),
                }
            } else if parts.len() == 2 {
                if let (Some(c1), Some(c2)) = (
                    parse_mana_symbol_color(parts[0]),
                    parse_mana_symbol_color(parts[1]),
                ) {
                    cost.hybrid.push((c1, c2));
                } else {
                    return Err(ParseError::UnsupportedMana(sym_upper));
                }
            } else {
                return Err(ParseError::UnsupportedMana(sym_upper));
            }
        } else {
            match sym_upper.as_str() {
                "W" => cost.white += 1,
                "U" => cost.blue += 1,
                "B" => cost.black += 1,
                "R" => cost.red += 1,
                "G" => cost.green += 1,
                "C" => cost.colorless += 1,
                "S" => cost.snow += 1,
                other => return Err(ParseError::UnsupportedMana(other.to_string())),
            }
        }
    }

    Ok(Some(cost))
}

fn parse_mana_symbol_color(s: &str) -> Option<ManaColor> {
    match s {
        "W" => Some(ManaColor::White),
        "U" => Some(ManaColor::Blue),
        "B" => Some(ManaColor::Black),
        "R" => Some(ManaColor::Red),
        "G" => Some(ManaColor::Green),
        "C" => Some(ManaColor::Colorless),
        _ => None,
    }
}

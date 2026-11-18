use crate::error::ParseError;
use mtg_ir::mana::ManaCost;

/// Parses a mana cost string such as "{2}{G}{G}{G}" into a `ManaCost`.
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
        } else {
            match sym_upper.as_str() {
                "W" => cost.white += 1,
                "U" => cost.blue += 1,
                "B" => cost.black += 1,
                "R" => cost.red += 1,
                "G" => cost.green += 1,
                "C" => cost.colorless += 1,
                other => return Err(ParseError::UnsupportedMana(other.to_string())),
            }
        }
    }

    Ok(Some(cost))
}

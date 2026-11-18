//! Parser from card text and Oracle text to mtg-ir CardFace.

pub mod error;
pub mod mana;
pub mod spell;
pub mod type_line;

pub use error::ParseError;
pub use mana::parse_mana_cost;
pub use spell::{parse_cost, parse_filter, parse_keyword_line, parse_oracle_line, parse_sentence};
pub use type_line::{ParsedTypeLine, parse_type_line};

use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::PlayerRef;
use mtg_ir::{Ability, CardFace};
use regex::Regex;
use std::sync::LazyLock;

static RE_REMINDER_TEXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\([^\)]*\)").unwrap());

/// Parses card fields into a typed `CardFace`.
pub fn parse_card(
    name: &str,
    mana_cost: Option<&str>,
    type_line: &str,
    oracle_text: Option<&str>,
    power: Option<&str>,
    toughness: Option<&str>,
) -> Result<CardFace, ParseError> {
    let parsed_cost = match mana_cost {
        Some(s) => parse_mana_cost(s)?,
        None => None,
    };

    let parsed_types = parse_type_line(type_line)?;

    let parsed_power = match power {
        Some(s) if !s.trim().is_empty() => {
            let p = s.trim().parse::<i32>().map_err(|_| {
                ParseError::InvalidPowerToughness(format!("Non-integer power: '{s}'"))
            })?;
            Some(p)
        }
        _ => None,
    };

    let parsed_toughness = match toughness {
        Some(s) if !s.trim().is_empty() => {
            let t = s.trim().parse::<i32>().map_err(|_| {
                ParseError::InvalidPowerToughness(format!("Non-integer toughness: '{s}'"))
            })?;
            Some(t)
        }
        _ => None,
    };

    let mut keywords: Vec<KeywordId> = Vec::new();
    let mut abilities: Vec<Ability> = Vec::new();
    let mut additional_costs: Vec<Cost> = Vec::new();

    // Basic land intrinsic mana ability (rule 305.6)
    if parsed_types.card_types.contains(&CardType::Land) {
        for sub in &parsed_types.subtypes {
            let lower = sub.to_lowercase();
            let produced = if lower.ends_with("plains") {
                Some(ManaCost {
                    white: 1,
                    ..Default::default()
                })
            } else if lower.ends_with("island") {
                Some(ManaCost {
                    blue: 1,
                    ..Default::default()
                })
            } else if lower.ends_with("swamp") {
                Some(ManaCost {
                    black: 1,
                    ..Default::default()
                })
            } else if lower.ends_with("mountain") {
                Some(ManaCost {
                    red: 1,
                    ..Default::default()
                })
            } else if lower.ends_with("forest") {
                Some(ManaCost {
                    green: 1,
                    ..Default::default()
                })
            } else {
                None
            };

            if let Some(cost) = produced {
                abilities.push(Ability::Activated {
                    costs: vec![Cost::Tap],
                    effects: vec![Effect::AddMana {
                        player: PlayerRef::You,
                        mana: ManaProduction::Fixed(cost),
                    }],
                    is_mana_ability: true,
                });
            }
        }
    }

    // Parse Oracle text if present
    if let Some(text) = oracle_text {
        let stripped = RE_REMINDER_TEXT.replace_all(text, " ");
        for raw_line in stripped.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }

            // Keyword line check
            if let Some(kws) = parse_keyword_line(line) {
                for kw in kws {
                    if !keywords.contains(&kw) {
                        keywords.push(kw);
                    }
                    abilities.push(Ability::Keyword(kw));
                }
                continue;
            }

            if let Some(ab) = parse_oracle_line(line, name, &mut additional_costs)? {
                if let Ability::Keyword(kw) = ab
                    && !keywords.contains(&kw)
                {
                    keywords.push(kw);
                }
                abilities.push(ab);
            }
        }
    }

    Ok(CardFace {
        name: name.to_string(),
        mana_cost: parsed_cost,
        additional_costs,
        card_types: parsed_types.card_types,
        supertypes: parsed_types.supertypes,
        subtypes: parsed_types.subtypes,
        power: parsed_power,
        toughness: parsed_toughness,
        keywords,
        abilities,
    })
}

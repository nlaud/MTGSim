//! Parser from card text and Oracle text to mtg-ir CardFace.

#![allow(clippy::collapsible_if, clippy::large_enum_variant)]

pub mod ast;
pub mod error;
pub mod grammar;
pub mod lower;
pub mod mana;
pub mod normalize;
pub mod registry;
pub mod tokenize;
pub mod type_line;

pub use error::ParseError;
pub use mana::parse_mana_cost;
pub use normalize::normalize_oracle_text;
pub use type_line::{ParsedTypeLine, parse_type_line};

// Backwards-compatible re-exports for existing tests and call sites
pub use grammar::{
    parse_costs as parse_cost, parse_line as parse_oracle_line, parse_noun_phrase, parse_sentence,
    try_parse_keyword_line as parse_keyword_line,
};

use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::PlayerRef;
use mtg_ir::{Ability, CardFace};

/// Parses card fields into a typed `CardFace`.
#[allow(clippy::too_many_arguments)]
pub fn parse_card(
    name: &str,
    mana_cost: Option<&str>,
    type_line: &str,
    oracle_text: Option<&str>,
    power: Option<&str>,
    toughness: Option<&str>,
    loyalty: Option<&str>,
    defense: Option<&str>,
) -> Result<CardFace, ParseError> {
    if type_line.contains("//") || mana_cost.is_some_and(|c| c.contains("//")) {
        return Err(ParseError::Unparsed(
            "Multi-face card not supported".to_string(),
        ));
    }

    let parsed_cost = match mana_cost {
        Some(s) => parse_mana_cost(s)?,
        None => None,
    };

    let parsed_types = parse_type_line(type_line)?;

    let parsed_power = match power {
        Some(s) if !s.trim().is_empty() => {
            if s.trim() == "*" {
                Some(0)
            } else {
                let p = s.trim().parse::<i32>().map_err(|_| {
                    ParseError::InvalidPowerToughness(format!("Non-integer power: '{s}'"))
                })?;
                Some(p)
            }
        }
        _ => None,
    };

    let parsed_toughness = match toughness {
        Some(s) if !s.trim().is_empty() => {
            if s.trim() == "*" {
                Some(0)
            } else {
                let t = s.trim().parse::<i32>().map_err(|_| {
                    ParseError::InvalidPowerToughness(format!("Non-integer toughness: '{s}'"))
                })?;
                Some(t)
            }
        }
        _ => None,
    };

    let parsed_loyalty = match loyalty {
        Some(s) if !s.trim().is_empty() => {
            let l = s
                .trim()
                .parse::<i32>()
                .map_err(|_| ParseError::Unparsed(format!("Non-integer loyalty: '{s}'")))?;
            Some(l)
        }
        _ => None,
    };

    let parsed_defense = match defense {
        Some(s) if !s.trim().is_empty() => {
            let d = s
                .trim()
                .parse::<i32>()
                .map_err(|_| ParseError::Unparsed(format!("Non-integer defense: '{s}'")))?;
            Some(d)
        }
        _ => None,
    };

    let mut keywords: Vec<KeywordId> = Vec::new();
    let mut abilities: Vec<Ability> = Vec::new();
    let mut additional_costs: Vec<Cost> = Vec::new();
    let mut enchant_filter = None;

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
                    restrictions: Vec::new(),
                });
            }
        }
    }

    // Parse Oracle text if present
    if let Some(text) = oracle_text {
        // Step 1: Normalize (strip reminder text, replace card name and self references across ALL abilities)
        let normalized = normalize_oracle_text(text, name);

        for raw_line in normalized.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }

            // Step 2: Tokenize
            let tokens = tokenize::tokenize(line);
            if tokens.is_empty() {
                continue;
            }

            let mut stream = grammar::TokenStream::new(&tokens, line);

            // Check if entire line is a keyword line (e.g. "Flying, first strike, vigilance")
            if let Some(kws) = grammar::try_parse_keyword_line(&mut stream) {
                for kw in kws {
                    if !keywords.contains(&kw) {
                        keywords.push(kw);
                    }
                    abilities.push(Ability::Keyword(kw));
                }
                continue;
            }

            // Step 3: Parse to AST with grammar
            let mut line_additional = Vec::new();
            let parsed_ab = grammar::parse_line(&mut stream, &mut line_additional)?;
            for c in line_additional {
                let mut dummy_ctx = lower::LoweringContext::new();
                additional_costs.push(lower::lower_cost(&c, &mut dummy_ctx)?);
            }

            if let Some(ast) = parsed_ab {
                // Step 4: Lower AST to IR with reference resolver
                for a in ast.flatten() {
                    if let ast::AbilityAst::Enchant(np) = a {
                        let filter = lower::lower_filter(&np)?;
                        enchant_filter = Some(filter);
                    } else {
                        let ab = lower::lower_ability(&a, &mut additional_costs)?;
                        if let Ability::Keyword(kw) = ab
                            && !keywords.contains(&kw)
                        {
                            keywords.push(kw);
                        }
                        abilities.push(ab);
                    }
                }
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
        loyalty: parsed_loyalty,
        defense: parsed_defense,
        enchant_filter,
        keywords,
        abilities,
    })
}

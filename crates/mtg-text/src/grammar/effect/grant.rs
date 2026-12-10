//! Parser for granted abilities, ward, and copy exceptions.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::effect::pump::try_parse_next_keyword;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

/// The rules text of a predefined token's ability (rule 111.10), `None` for a token whose
/// ability this game cannot express.
pub(crate) fn predefined_token_abilities(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "treasure" => Some(&["{T}, Sacrifice ~: Add one mana of any color."]),
        "food" => Some(&["{2}, {T}, Sacrifice ~: You gain 3 life."]),
        "clue" => Some(&["{2}, Sacrifice ~: Draw a card."]),
        "mutagen" => Some(&[
            "{1}, {T}, Sacrifice ~: Put a +1/+1 counter on target creature. Activate only as a sorcery.",
        ]),
        "gold" => Some(&["Sacrifice ~: Add one mana of any color."]),
        "heartwood" => Some(&["{T}: Add {R} or {G}."]),
        // The front face of the double-faced token (rule 111.10i).
        "incubator" => Some(&["{2}: Transform ~."]),
        "blood" => Some(&["{1}, {T}, Discard a card, Sacrifice ~: Draw a card."]),
        "powerstone" => Some(&["{T}: Add {C}. Spend this mana only on artifact spells."]),
        "vibranium" => Some(&["{T}: Add {C}. Spend this mana only on artifact spells."]),
        _ => None,
    }
}

/// Reads a quoted ability, or "crew N", that a token or an object is given.
pub fn try_parse_granted_ability(
    stream: &mut TokenStream,
) -> Result<Option<AbilityAst>, ParseError> {
    if let Some(text) = stream.take_quoted() {
        return Ok(Some(crate::grammar::sentence::parse_embedded_ability(
            &text,
        )?));
    }
    let cp = stream.checkpoint();
    if stream.match_word("crew") {
        if let Some(Token::Number(n)) = stream.peek_token() {
            let n = *n as u32;
            stream.next();
            return Ok(Some(crate::grammar::sentence::crew_ability(n)));
        }
        stream.restore(cp);
    }
    Ok(None)
}

/// Reads what an object gains: keywords, quoted abilities and "crew N", joined by "and" and
/// commas, as in `flying, "Whenever ~ attacks, draw a card," and crew 2`.
pub fn parse_grants(
    stream: &mut TokenStream,
) -> Result<Vec<ContinuousModificationAst>, ParseError> {
    let mut grants = Vec::new();
    loop {
        if let Some(kw) = try_parse_next_keyword(stream) {
            grants.push(ContinuousModificationAst::AddKeyword(kw));
        } else if let Some(costs) = try_parse_ward(stream) {
            grants.push(ContinuousModificationAst::AddAbility(Box::new(
                AbilityAst::Ward(costs),
            )));
        } else if let Some(ability) = try_parse_granted_ability(stream)? {
            grants.push(ContinuousModificationAst::AddAbility(Box::new(ability)));
        } else {
            break;
        }
        // Another grant follows after a comma, "and", or both.
        let cp = stream.checkpoint();
        let comma = stream.match_exact_token(&Token::Comma);
        let and = stream.match_word("and");
        if !(comma || and) || !has_grant_ahead(stream) {
            stream.restore(cp);
            break;
        }
    }
    if grants.is_empty() {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    Ok(grants)
}

/// Reads "ward {4}" or "ward - pay 3 life" that an object is given.
pub(crate) fn try_parse_ward(stream: &mut TokenStream) -> Option<Vec<CostAst>> {
    let cp = stream.checkpoint();
    if stream.match_word("ward") {
        let _ = stream.match_exact_token(&Token::Minus);
        if let Ok(costs) = crate::grammar::cost::parse_costs(stream) {
            return Some(costs);
        }
    }
    stream.restore(cp);
    None
}

/// Whether a keyword, quoted ability or "crew" follows.
pub(crate) fn has_grant_ahead(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    let found = try_parse_next_keyword(stream).is_some()
        || stream.peek_token() == Some(&Token::Symbol('"'))
        || stream.peek_word() == Some("crew")
        || stream.peek_word() == Some("ward");
    stream.restore(cp);
    found
}

/// Reads ", except it has <grants>" after a copy.
pub fn parse_copy_exceptions(
    stream: &mut TokenStream,
) -> Result<Vec<ContinuousModificationAst>, ParseError> {
    let cp = stream.checkpoint();
    let _ = stream.match_exact_token(&Token::Comma);
    if stream.match_word("except") {
        // "if it's a creature, it has haste": only when the copy is of that type (rule 707.9f).
        let cp_if = stream.checkpoint();
        if stream.match_word("if")
            && (stream.match_word("it's") || (stream.match_word("it") && stream.match_word("is")))
            && (stream.match_word("a") || stream.match_word("an"))
            && let Some(card_type) = stream
                .peek_word()
                .and_then(|w| crate::registry::parse_card_type(&w.to_lowercase()))
        {
            stream.next();
            let _ = stream.match_exact_token(&Token::Comma);
            let inner = parse_copy_exceptions_body(stream)?;
            if !inner.is_empty() {
                return Ok(vec![ContinuousModificationAst::IfCopyHasType {
                    card_type,
                    modifications: inner,
                }]);
            }
        }
        stream.restore(cp_if);
        let mods = parse_copy_exceptions_body(stream)?;
        if mods.is_empty() {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        return Ok(mods);
    }
    stream.restore(cp);
    Ok(Vec::new())
}

/// What an exception says about the copy, after "except".
fn parse_copy_exceptions_body(
    stream: &mut TokenStream,
) -> Result<Vec<ContinuousModificationAst>, ParseError> {
    {
        let cp_has = stream.checkpoint();
        if stream.match_word("it") && (stream.match_word("has") || stream.match_word("have")) {
            return parse_grants(stream);
        }
        stream.restore(cp_has);
        // "it enters with two additional +1/+1 counters on it" (rule 707.9e)
        let cp_enters = stream.checkpoint();
        if stream.match_word("it") && stream.match_word("enters") {
            if stream.match_word("the") {
                let _ = stream.match_word("battlefield");
            }
            if stream.match_word("with") {
                if let Ok((counter, count)) =
                    crate::grammar::replacement::parse_enters_counters(stream)
                {
                    return Ok(vec![ContinuousModificationAst::EntersWithCounters {
                        counter,
                        count,
                    }]);
                }
            }
        }
        stream.restore(cp_enters);
        // "it's an artifact in addition to its other types"
        let cp_is = stream.checkpoint();
        if stream.match_word("it's") || (stream.match_word("it") && stream.match_word("is")) {
            // Rule 707.9b: "it's 1/1" or "it's blue" sets that characteristic of the copy.
            if let Some(Token::Pt(p, t)) = stream.peek_token().cloned() {
                stream.next();
                return Ok(vec![ContinuousModificationAst::SetPt {
                    power: ValueAst::Fixed(p as i64),
                    toughness: ValueAst::Fixed(t as i64),
                }]);
            }
            if let Some(color) = stream.peek_word().and_then(crate::registry::parse_color) {
                stream.next();
                return Ok(vec![ContinuousModificationAst::SetColors(vec![color])]);
            }
            if let Some(mods) = crate::grammar::static_ability::parse_type_change(stream)? {
                return Ok(mods);
            }
            stream.restore(cp_is);
        }
        Ok(Vec::new())
    }
}

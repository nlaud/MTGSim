//! Parser for granted abilities, ward, and copy exceptions.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::effect::pump::try_parse_next_keyword;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

/// The rules text of a predefined token's ability (rule 111.10), `None` for a token whose
/// ability this game cannot express.
pub(crate) fn predefined_token_ability(name: &str) -> Option<&'static str> {
    match name {
        "treasure" => Some("{T}, Sacrifice ~: Add one mana of any color."),
        "food" => Some("{2}, {T}, Sacrifice ~: You gain 3 life."),
        "clue" => Some("{2}, Sacrifice ~: Draw a card."),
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
        if stream.match_word("it") && (stream.match_word("has") || stream.match_word("have")) {
            return parse_grants(stream);
        }
        // "it's an artifact in addition to its other types"
        let cp_is = stream.checkpoint();
        if stream.match_word("it's") || (stream.match_word("it") && stream.match_word("is")) {
            if let Some(mods) = crate::grammar::static_ability::parse_type_change(stream)? {
                return Ok(mods);
            }
            stream.restore(cp_is);
        }
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    stream.restore(cp);
    Ok(Vec::new())
}

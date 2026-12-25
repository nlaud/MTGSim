use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::activated_keywords::parse_activated_keyword;
use crate::grammar::effect::pump::try_parse_next_keyword;
use crate::grammar::keyword_ability::parse_keyword_abilities;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

pub(crate) fn predefined_token_abilities(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "treasure" => Some(&["{T}, Sacrifice ~: Add one mana of any color."]),
        "food" => Some(&["{2}, {T}, Sacrifice ~: You gain 3 life."]),
        "clue" => Some(&["{2}, Sacrifice ~: Draw a card."]),
        "shard" => Some(&["{2}, Sacrifice ~: Scry 1. Draw a card."]),
        "lander" => Some(&[
            "{2}, {T}, Sacrifice ~: Search your library for a basic land card, put it onto the battlefield tapped, then shuffle your library.",
        ]),
        "mutagen" => Some(&[
            "{1}, {T}, Sacrifice ~: Put a +1/+1 counter on target creature. Activate only as a sorcery.",
        ]),
        "map" => Some(&[
            "{1}, {T}, Sacrifice ~: Target creature you control explores. Activate only as a sorcery.",
        ]),
        "junk" => Some(&[
            "{T}, Sacrifice ~: Exile the top card of your library. You may play that card this turn. Activate only as a sorcery.",
        ]),
        "gold" => Some(&["Sacrifice ~: Add one mana of any color."]),
        "heartwood" => Some(&["{T}: Add {R} or {G}."]),
        "incubator" => Some(&["{2}: Transform ~."]),
        "blood" => Some(&["{1}, {T}, Discard a card, Sacrifice ~: Draw a card."]),
        "powerstone" => Some(&["{T}: Add {C}. Spend this mana only on artifact spells."]),
        "vibranium" => Some(&["{T}: Add {C}. Spend this mana only on artifact spells."]),
        _ => None,
    }
}

pub fn try_parse_granted_ability(
    stream: &mut TokenStream,
) -> Result<Option<AbilityAst>, ParseError> {
    if let Some(text) = stream.take_quoted() {
        return Ok(Some(crate::grammar::sentence::parse_embedded_ability(
            &text,
        )?));
    }
    let cp = stream.checkpoint();
    let saddles = stream.match_word("saddle");
    if saddles || stream.match_word("crew") {
        if let Some(Token::Number(n)) = stream.peek_token() {
            let n = *n as u32;
            stream.next();
            return Ok(Some(if saddles {
                crate::grammar::sentence::saddle_ability(n)
            } else {
                crate::grammar::sentence::crew_ability(n, Vec::new())
            }));
        }
        stream.restore(cp);
    }
    Ok(None)
}

pub fn parse_grants(
    stream: &mut TokenStream,
) -> Result<Vec<ContinuousModificationAst>, ParseError> {
    let mut grants = Vec::new();
    loop {
        if let Some(kas) = parse_keyword_abilities(stream) {
            grants.extend(kas.into_iter().map(|ability| {
                ContinuousModificationAst::AddAbility(Box::new(AbilityAst::Keyword(ability)))
            }));
        } else if let Some(kw) = try_parse_next_keyword(stream) {
            grants.push(ContinuousModificationAst::AddKeyword(kw));
        } else if let Some(ability) = parse_activated_keyword(stream) {
            grants.push(ContinuousModificationAst::AddAbility(Box::new(ability)));
        } else if let Some(ability) = try_parse_granted_ability(stream)? {
            grants.push(ContinuousModificationAst::AddAbility(Box::new(ability)));
        } else {
            break;
        }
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

pub(crate) fn has_grant_ahead(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    let found = parse_keyword_abilities(stream).is_some()
        || parse_activated_keyword(stream).is_some()
        || try_parse_next_keyword(stream).is_some()
        || stream.peek_token() == Some(&Token::Symbol('"'))
        || matches!(stream.peek_word(), Some("crew" | "saddle"));
    stream.restore(cp);
    found
}

pub fn parse_copy_exceptions(
    stream: &mut TokenStream,
) -> Result<Vec<ContinuousModificationAst>, ParseError> {
    let cp = stream.checkpoint();
    let _ = stream.match_exact_token(&Token::Comma);
    if stream.match_word("except") {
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

fn parse_copy_exceptions_body(
    stream: &mut TokenStream,
) -> Result<Vec<ContinuousModificationAst>, ParseError> {
    {
        let cp_has = stream.checkpoint();
        if stream.match_word("it") && (stream.match_word("has") || stream.match_word("have")) {
            return parse_grants(stream);
        }
        stream.restore(cp_has);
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
        let cp_is = stream.checkpoint();
        if stream.match_word("it's") || (stream.match_word("it") && stream.match_word("is")) {
            if let Some(Token::BasePt(p, t)) = stream.peek_token().cloned() {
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

//! Parser for full sentences, clauses, and lines.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::cost::parse_costs;
use crate::grammar::noun_phrase::{parse_noun_phrase, parse_value_expression};
use crate::grammar::stream::TokenStream;
use crate::grammar::verb::parse_verb_clause;
use crate::registry::parse_keyword;
use crate::tokenize::Token;

/// Checks if a line is a pure keyword line (e.g. "Flying", "First strike, vigilance").
/// Keeps every keyword on the line.
pub fn try_parse_keyword_line(stream: &mut TokenStream) -> Option<Vec<mtg_ir::keyword::KeywordId>> {
    let cp = stream.checkpoint();
    let mut keywords = Vec::new();

    while stream.has_more() {
        if stream.peek_token() == Some(&Token::Period) {
            stream.next();
            continue;
        }
        if stream.peek_token() == Some(&Token::Comma) {
            stream.next();
            continue;
        }

        // Try single-word or multi-word keywords (e.g. "first strike", "double strike")
        let mut matched = false;
        if let Some(w1) = stream.peek_word() {
            let w1_lower = w1.to_lowercase();
            if let Some(w2_tok) = stream.peek_at(1) {
                if let Token::Word(w2) = &w2_tok.token {
                    let combined = format!("{} {}", w1_lower, w2.to_lowercase());
                    if let Some(kw) = parse_keyword(&combined) {
                        keywords.push(kw);
                        stream.next();
                        stream.next();
                        matched = true;
                    }
                }
            }
            if !matched {
                if let Some(kw) = parse_keyword(&w1_lower) {
                    keywords.push(kw);
                    stream.next();
                    matched = true;
                }
            }
        }

        if !matched {
            stream.restore(cp);
            return None;
        }
    }

    if keywords.is_empty() {
        stream.restore(cp);
        None
    } else {
        Some(keywords)
    }
}

/// Parses an oracle text line into an `AbilityAst`.
/// A pure keyword line goes through `try_parse_keyword_line` first, which keeps every keyword.
pub fn parse_line(
    stream: &mut TokenStream,
    additional_costs: &mut Vec<CostAst>,
) -> Result<Option<AbilityAst>, ParseError> {
    if !stream.has_more() {
        return Ok(None);
    }

    // 1. Check for "As an additional cost to cast ~,"
    if stream.match_word("as")
        && stream.match_word("an")
        && stream.match_word("additional")
        && stream.match_word("cost")
        && stream.match_word("to")
        && stream.match_word("cast")
        && stream.match_exact_token(&Token::SelfRef)
    {
        let _ = stream.match_exact_token(&Token::Comma);
        // Cost clause, e.g. "sacrifice a creature"
        let costs = parse_costs(stream)?;
        additional_costs.extend(costs);
        let _ = stream.match_exact_token(&Token::Period);
        if !stream.has_more() {
            return Ok(None);
        }
    }

    // 2. Check for activated ability containing colon ':'
    // Scan ahead for ':' before any period
    let cp_act = stream.checkpoint();
    let mut has_colon = false;
    let mut peek_idx = 0;
    while let Some(tok) = stream.peek_at(peek_idx) {
        if tok.token == Token::Colon {
            has_colon = true;
            break;
        }
        if tok.token == Token::Period {
            break;
        }
        peek_idx += 1;
    }

    if has_colon {
        let costs = parse_costs(stream)?;
        if !stream.match_exact_token(&Token::Colon) {
            stream.restore(cp_act);
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        let mut sentences = Vec::new();
        let mut restrictions = Vec::new();

        while stream.has_more() {
            if stream.peek_token() == Some(&Token::Period) {
                stream.next();
                continue;
            }
            let restrs = parse_restrictions(stream);
            if !restrs.is_empty() {
                restrictions.extend(restrs);
                continue;
            }
            if skip_regeneration_rider(stream) {
                continue;
            }
            let prev_pos = stream.checkpoint();
            let sentence = parse_sentence(stream)?;
            if stream.pos() == prev_pos {
                return Err(ParseError::Unparsed(stream.remaining_span()));
            }
            sentences.push(sentence);
        }

        let is_mana_ability = sentences
            .iter()
            .any(|s| s.verbs.iter().any(|v| matches!(v, VerbAst::AddMana { .. })));
        return Ok(Some(AbilityAst::Activated {
            costs,
            effects: sentences,
            is_mana_ability,
            restrictions,
        }));
    }

    // 3. Regular spell effect sentence(s)
    let sentences = parse_sentences(stream)?;
    if sentences.is_empty() {
        Ok(None)
    } else {
        Ok(Some(AbilityAst::SpellEffect(sentences)))
    }
}

/// Parses one or more sentences in the stream.
pub fn parse_sentences(stream: &mut TokenStream) -> Result<Vec<SentenceAst>, ParseError> {
    let mut sentences = Vec::new();

    while stream.has_more() {
        if stream.peek_token() == Some(&Token::Period) {
            stream.next();
            continue;
        }

        // "It can't be regenerated." changes nothing here: the game has no regeneration.
        if skip_regeneration_rider(stream) {
            continue;
        }

        let prev_pos = stream.checkpoint();
        let sentence = parse_sentence(stream)?;
        if stream.pos() == prev_pos {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        sentences.push(sentence);
    }

    Ok(sentences)
}

fn parse_restrictions(stream: &mut TokenStream) -> Vec<mtg_ir::ability::ActivationRestriction> {
    let cp = stream.checkpoint();
    let mut restrictions = Vec::new();
    if stream.match_word("activate") {
        let _ = stream.match_word("this");
        let _ = stream.match_word("ability");
        if stream.match_word("only") {
            let mut matched_any = false;
            loop {
                if stream.match_word("as") && stream.match_word("a") && stream.match_word("sorcery")
                {
                    restrictions.push(mtg_ir::ability::ActivationRestriction::SorcerySpeed);
                    matched_any = true;
                } else if stream.match_word("once")
                    && (stream.match_word("each") || stream.match_word("a"))
                    && stream.match_word("turn")
                {
                    restrictions.push(mtg_ir::ability::ActivationRestriction::OncePerTurn);
                    matched_any = true;
                } else {
                    break;
                }
                if stream.match_word("and") {
                    let _ = stream.match_word("only");
                    continue;
                }
                break;
            }
            if matched_any {
                let _ = stream.match_exact_token(&Token::Period);
                return restrictions;
            }
        }
    }
    stream.restore(cp);
    restrictions
}

fn skip_regeneration_rider(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    if (stream.match_word("it") || stream.match_word("they"))
        && (stream.match_word("can't") || stream.match_word("cant"))
        && stream.match_word("be")
        && stream.match_word("regenerated")
    {
        let _ = stream.match_exact_token(&Token::Period);
        return true;
    }
    stream.restore(cp);
    false
}

/// Parses a single sentence: leading modifiers, verb clauses, trailing for-each, where X is.
pub fn parse_sentence(stream: &mut TokenStream) -> Result<SentenceAst, ParseError> {
    let mut for_each: Option<ForEachAst> = None;
    let mut where_x: Option<ValueAst> = None;
    let mut verbs = Vec::new();

    // Check for leading "For each opponent," or "For each player,"
    let cp_lead = stream.checkpoint();
    if stream.match_word("for") && stream.match_word("each") {
        if stream.match_word("opponent") {
            let _ = stream.match_exact_token(&Token::Comma);
            for_each = Some(ForEachAst::Leading(SubjectAst::EachOpponent));
        } else if stream.match_word("player") {
            let _ = stream.match_exact_token(&Token::Comma);
            for_each = Some(ForEachAst::Leading(SubjectAst::EachPlayer));
        } else {
            stream.restore(cp_lead);
        }
    }

    // Parse main verb clause
    let verb = parse_verb_clause(stream)?;
    verbs.push(verb);

    // Trailing clauses: "for each <noun phrase>", "where X is <value>"
    while stream.has_more() {
        if stream.peek_token() == Some(&Token::Period) {
            stream.next();
            break;
        }

        let cp = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Comma);

        if stream.match_word("for") && stream.match_word("each") {
            let np = parse_noun_phrase(stream)?;
            for_each = Some(ForEachAst::Trailing(np));
            continue;
        }

        if stream.match_word("where") {
            if stream.match_exact_token(&Token::Variable('X')) && stream.match_word("is") {
                where_x = Some(parse_value_expression(stream)?);
                continue;
            }
        }

        stream.restore(cp);
        break;
    }

    Ok(SentenceAst {
        verbs,
        for_each,
        where_x,
    })
}

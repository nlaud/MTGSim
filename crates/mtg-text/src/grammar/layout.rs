//! Parser for card layout lines: saga chapters and the like.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::effect::parse_sentences;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

pub(crate) fn parse_roman_numeral(word: &str) -> Option<u32> {
    match word.to_uppercase().as_str() {
        "I" => Some(1),
        "II" => Some(2),
        "III" => Some(3),
        "IV" => Some(4),
        "V" => Some(5),
        "VI" => Some(6),
        "VII" => Some(7),
        _ => None,
    }
}

/// Parses a saga chapter line ("I, II - <effect>") into one triggered ability per chapter.
/// Returns `None`, with the stream unmoved, when the line is not a chapter line.
pub(crate) fn parse_saga_chapters(
    stream: &mut TokenStream,
) -> Result<Option<AbilityAst>, ParseError> {
    let cp_saga = stream.checkpoint();
    let mut chapters = Vec::new();
    while let Some(w) = stream.peek_word() {
        if let Some(ch) = parse_roman_numeral(w) {
            stream.next();
            chapters.push(ch);
            let _ = stream.match_exact_token(&Token::Comma) || stream.match_word("and");
        } else {
            break;
        }
    }
    if !chapters.is_empty()
        && (stream.match_exact_token(&Token::Minus)
            || stream.match_exact_token(&Token::Colon)
            || stream.match_exact_token(&Token::Comma)
            || stream.match_word("-"))
    {
        let sentences = parse_sentences(stream)?;
        let abilities: Vec<AbilityAst> = chapters
            .into_iter()
            .map(|ch| {
                AbilityAst::Triggered(TriggeredAbilityAst {
                    trigger: TriggerAst::When(EventPatternAst::SagaChapter {
                        saga: NounPhraseAst::self_ref(),
                        chapter: Some(ch),
                    }),
                    intervening_if: None,
                    limit: None,
                    optional: false,
                    effects: sentences.clone(),
                })
            })
            .collect();
        if abilities.len() == 1 {
            return Ok(Some(abilities.into_iter().next().unwrap()));
        } else {
            return Ok(Some(AbilityAst::Multiple(abilities)));
        }
    } else {
        stream.restore(cp_saga);
    }
    Ok(None)
}

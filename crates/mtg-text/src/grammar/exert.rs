use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::{match_words, parse_triggered_body};
use crate::tokenize::Token;

pub(crate) fn parse_exert_as_it_attacks(
    stream: &mut TokenStream,
) -> Result<Option<AbilityAst>, ParseError> {
    let cp = stream.checkpoint();
    if !match_words(stream, &["you", "may", "exert"])
        || !stream.match_exact_token(&Token::SelfRef)
        || !stream.match_word("as")
        || !["it", "he", "she"].iter().any(|w| stream.match_word(w))
        || !stream.match_word("attacks")
        || !stream.match_exact_token(&Token::Period)
    {
        stream.restore(cp);
        return Ok(None);
    }
    let exert = AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst::self_ref(),
        modifications: vec![ContinuousModificationAst::MayExertAsItAttacks],
        condition: None,
        replacement: None,
    });
    if !stream.has_more() {
        return Ok(Some(exert));
    }
    if !match_words(stream, &["when", "you", "do"]) || !stream.match_exact_token(&Token::Comma) {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    let when_you_do = parse_triggered_body(
        stream,
        TriggerAst::When(EventPatternAst::Exert {
            filter: NounPhraseAst::self_ref(),
            as_it_attacks: true,
        }),
        None,
    )?;
    Ok(Some(AbilityAst::Multiple(vec![exert, when_you_do])))
}

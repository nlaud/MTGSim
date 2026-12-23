use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::sentence::parse_embedded_ability;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;

pub(crate) fn parse_transforms_event(
    stream: &mut TokenStream,
    filter: NounPhraseAst,
) -> Result<EventPatternAst, ParseError> {
    let into = stream
        .match_word("into")
        .then(|| parse_noun_phrase(stream))
        .transpose()?;
    Ok(EventPatternAst::Transforms { filter, into })
}

pub(crate) fn parse_emblem_as_it_transforms(
    stream: &mut TokenStream,
) -> Result<Option<AbilityAst>, ParseError> {
    let cp = stream.checkpoint();
    let transforms = stream.match_word("as")
        && (stream.match_exact_token(&Token::SelfRef)
            || (stream.match_word("this")
                && (stream.match_word("creature") || stream.match_word("permanent"))))
        && match_words(stream, &["transforms", "into"])
        && stream.match_exact_token(&Token::SelfRef)
        && stream.match_exact_token(&Token::Comma)
        && match_words(stream, &["you", "get", "an", "emblem", "with"]);
    let Some(text) = transforms.then(|| stream.take_quoted()).flatten() else {
        stream.restore(cp);
        return Ok(None);
    };
    let _ = stream.match_exact_token(&Token::Period);
    Ok(Some(AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst::self_ref(),
        modifications: Vec::new(),
        condition: None,
        replacement: Some(ReplacementEffectAst {
            is_self: true,
            condition: None,
            kind: ReplacementKindAst::AsTransformsGetEmblem {
                abilities: vec![parse_embedded_ability(&text)?],
            },
        }),
    })))
}

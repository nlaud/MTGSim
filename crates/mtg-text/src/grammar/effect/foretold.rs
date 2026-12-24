use crate::ast::{KeywordAbilityAst, VerbAst};
use crate::grammar::cards_have::foretell_for_less;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;

pub(crate) fn parse_becomes_foretold(stream: &mut TokenStream) -> Option<VerbAst> {
    let start = stream.checkpoint();
    if match_words(stream, &["it", "becomes", "plotted"]) {
        return Some(VerbAst::BecomePlotted);
    }
    stream.restore(start);
    if !match_words(stream, &["it", "becomes", "foretold"]) {
        stream.restore(start);
        return None;
    }
    let end = stream.checkpoint();
    let ability: Option<KeywordAbilityAst> = stream
        .match_exact_token(&Token::Period)
        .then(|| foretell_for_less(stream))
        .flatten();
    if ability.is_none() {
        stream.restore(end);
    }
    Some(VerbAst::BecomeForetold { ability })
}

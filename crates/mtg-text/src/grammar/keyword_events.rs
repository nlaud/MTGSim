use crate::ast::{EventPatternAst, NounPhraseAst};
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;
use mtg_ir::KeywordId;
use mtg_ir::trigger::AttackTargetFilter;

const ATTACKS_THE_LEADER: [&str; 12] = [
    "attacks", "the", "player", "with", "the", "most", "life", "or", "tied", "for", "most", "life",
];

const WHILE_CASTING_WITH_EMERGE: [&str; 6] = ["while", "casting", "a", "spell", "with", "emerge"];

pub(crate) fn parse_own_sacrifice(stream: &mut TokenStream) -> Option<EventPatternAst> {
    let start = stream.checkpoint();
    if !match_words(stream, &["you", "sacrifice"]) || !stream.match_exact_token(&Token::SelfRef) {
        stream.restore(start);
        return None;
    }
    let filter = NounPhraseAst::self_ref();
    Some(if match_words(stream, &WHILE_CASTING_WITH_EMERGE) {
        EventPatternAst::KeywordDone {
            keyword: KeywordId::Emerge,
            filter,
            other: None,
        }
    } else {
        EventPatternAst::Sacrificed { filter }
    })
}

pub(crate) fn parse_keyword_event(
    stream: &mut TokenStream,
    by: &NounPhraseAst,
) -> Option<EventPatternAst> {
    if match_words(stream, &ATTACKS_THE_LEADER) {
        return Some(EventPatternAst::AttacksTarget {
            attacker: by.clone(),
            target: AttackTargetFilter::PlayerWithMostLife,
        });
    }
    let done = |keyword, other| EventPatternAst::KeywordDone {
        keyword,
        filter: by.clone(),
        other,
    };
    if stream.match_word("evolves") {
        return Some(done(KeywordId::Evolve, None));
    }
    if match_words(stream, &["becomes", "renowned"]) {
        return Some(done(KeywordId::Renown, None));
    }
    let start = stream.checkpoint();
    if stream.match_word("exploits")
        && let Ok(exploited) = parse_noun_phrase(stream)
    {
        return Some(done(KeywordId::Exploit, Some(exploited)));
    }
    stream.restore(start);
    None
}

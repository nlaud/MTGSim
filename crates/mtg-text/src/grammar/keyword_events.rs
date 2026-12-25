use crate::ast::{AdjectiveAst, EventPatternAst, NounPhraseAst, ValueAst};
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value};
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
    if match_words(stream, &["becomes", "saddled"]) {
        return Some(done(KeywordId::Saddle, None));
    }
    if match_words(stream, &["attacks", "while", "saddled"]) {
        let mut mount = by.clone();
        mount.adjectives.push(AdjectiveAst::Saddled);
        return Some(EventPatternAst::Attacks {
            filter: mount,
            alone: false,
        });
    }
    if match_words(stream, &["becomes", "renowned"]) {
        return Some(done(KeywordId::Renown, None));
    }
    if stream.match_word("trains") {
        return Some(done(KeywordId::Training, None));
    }
    let start = stream.checkpoint();
    for (verb, keyword) in [
        ("exploits", KeywordId::Exploit),
        ("enlists", KeywordId::Enlist),
    ] {
        if stream.match_word(verb)
            && let Ok(other) = parse_noun_phrase(stream)
        {
            return Some(done(keyword, Some(other)));
        }
        stream.restore(start);
    }
    attacks_with_others(stream, by)
}

fn attacks_with_others(stream: &mut TokenStream, by: &NounPhraseAst) -> Option<EventPatternAst> {
    let start = stream.checkpoint();
    let parsed = others_that_attack(stream, by);
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed
}

fn others_that_attack(stream: &mut TokenStream, by: &NounPhraseAst) -> Option<EventPatternAst> {
    if !match_words(stream, &["and", "at", "least"]) {
        return None;
    }
    let ValueAst::Fixed(count) = parse_value(stream).ok()? else {
        return None;
    };
    if !stream.match_word("other") {
        return None;
    }
    let others = parse_noun_phrase(stream).ok()?;
    let stronger = match_words(stream, &["with", "greater", "power"]);
    stream
        .match_word("attack")
        .then(|| EventPatternAst::AttacksWith {
            filter: by.clone(),
            others,
            stronger,
            count: u32::try_from(count).unwrap_or(u32::MAX),
        })
}

use crate::ast::{HeadNounAst, NounPhraseAst, SentenceAst, VerbAst};
use crate::grammar::object_phrase::{parse_counter_kind, parse_value};
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;

fn reference(head: HeadNounAst) -> NounPhraseAst {
    NounPhraseAst {
        determiner: None,
        adjectives: Vec::new(),
        head,
        qualifiers: Vec::new(),
    }
}

pub(crate) fn parse_exile_with_counters(stream: &mut TokenStream) -> Option<[VerbAst; 2]> {
    let start = stream.checkpoint();
    let parsed = exile_with_counters(stream);
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed
}

fn exile_with_counters(stream: &mut TokenStream) -> Option<[VerbAst; 2]> {
    if !stream.match_word("exile") {
        return None;
    }
    let target = if stream.match_exact_token(&Token::SelfRef) {
        NounPhraseAst::self_ref()
    } else if stream.match_word("it") {
        reference(HeadNounAst::It)
    } else {
        return None;
    };
    if !stream.match_word("with") {
        return None;
    }
    let count = parse_value(stream).ok()?;
    let counter = parse_counter_kind(stream)?;
    let counters = stream.match_word("counters") || stream.match_word("counter");
    if !(counters && match_words(stream, &["on", "it"])) {
        return None;
    }
    Some([
        VerbAst::Exile {
            target,
            until: None,
        },
        VerbAst::PutCounters {
            target: reference(HeadNounAst::It),
            counter,
            count,
        },
    ])
}

pub(crate) fn parse_gains_suspend(stream: &mut TokenStream) -> bool {
    let start = stream.checkpoint();
    let _ = match_words(stream, &["if"])
        && (match_words(stream, &["it"]) || match_words(stream, &["that", "card"]))
        && match_words(stream, &["doesn't", "have", "suspend"])
        && stream.match_exact_token(&Token::Comma);
    if match_words(stream, &["it", "gains", "suspend"]) {
        return true;
    }
    stream.restore(start);
    false
}

pub(crate) fn plays_the_exiled_card(stream: &mut TokenStream) -> bool {
    let start = stream.checkpoint();
    let follows = match_words(stream, &["play", "the", "exiled", "card"]);
    stream.restore(start);
    follows
}

pub(crate) fn parse_may_play_exiled(stream: &mut TokenStream) -> Option<VerbAst> {
    let start = stream.checkpoint();
    if !match_words(
        stream,
        &[
            "you", "may", "play", "the", "exiled", "card", "without", "paying", "its", "mana",
            "cost",
        ],
    ) {
        stream.restore(start);
        return None;
    }
    let end = stream.checkpoint();
    if stream.match_word("if")
        && let Ok(condition) = crate::grammar::condition::parse_condition(stream)
    {
        return Some(VerbAst::Conditional {
            condition,
            sentence: Box::new(SentenceAst {
                verbs: vec![VerbAst::PlayExiled],
                for_each: None,
                where_x: None,
            }),
            instead: false,
        });
    }
    stream.restore(end);
    Some(VerbAst::PlayExiled)
}

pub(crate) fn play_window(stream: &mut TokenStream) -> Option<mtg_ir::PlayWindow> {
    if match_words(
        stream,
        &["until", "the", "end", "of", "your", "next", "turn"],
    ) {
        return Some(mtg_ir::PlayWindow::YourNextTurn);
    }
    (match_words(stream, &["this", "turn"]) || match_words(stream, &["until", "end", "of", "turn"]))
        .then_some(mtg_ir::PlayWindow::ThisTurn)
}

fn may_play_those_cards(stream: &mut TokenStream) -> Option<VerbAst> {
    let window = play_window(stream);
    if window.is_some() && !stream.match_exact_token(&Token::Comma) {
        return None;
    }
    if !match_words(stream, &["you", "may", "play"]) {
        return None;
    }
    let names_them = [
        &["that", "card"][..],
        &["those", "cards"],
        &["it"],
        &["them"],
    ]
    .into_iter()
    .any(|words| match_words(stream, words));
    if !names_them {
        return None;
    }
    let window = window.or_else(|| play_window(stream))?;
    Some(VerbAst::MayPlay { window })
}

pub(crate) fn parse_may_play_those_cards(stream: &mut TokenStream) -> Option<VerbAst> {
    let start = stream.checkpoint();
    let verb = may_play_those_cards(stream);
    if verb.is_none() {
        stream.restore(start);
    }
    verb
}

use crate::ast::*;
use crate::grammar::object_phrase::parse_counter_kind;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;
use mtg_ir::obj_ref::{CounterKind, ObjProperty};

fn itself(stream: &mut TokenStream) -> Option<Box<NounPhraseAst>> {
    let head = if stream.match_word("it") {
        HeadNounAst::It
    } else if stream.match_exact_token(&Token::SelfRef) {
        HeadNounAst::SelfToken
    } else {
        return None;
    };
    Some(Box::new(NounPhraseAst {
        determiner: None,
        adjectives: Vec::new(),
        head,
        qualifiers: Vec::new(),
    }))
}

fn counters_on(stream: &mut TokenStream) -> Option<ValueAst> {
    let counter = parse_counter_kind(stream)?;
    if !(stream.match_word("counter") || stream.match_word("counters")) || !stream.match_word("on")
    {
        return None;
    }
    Some(ValueAst::Property {
        of: itself(stream)?,
        prop: ObjProperty::CounterCount(counter),
    })
}

fn creatures_blocking(stream: &mut TokenStream) -> Option<ValueAst> {
    if !match_words(stream, &["creature", "blocking"]) {
        return None;
    }
    let of = itself(stream)?;
    let beyond = u32::from(match_words(stream, &["beyond", "the", "first"]));
    Some(ValueAst::CreaturesBlocking { of, beyond })
}

fn attempt<T>(
    stream: &mut TokenStream,
    parse: impl FnOnce(&mut TokenStream) -> Option<T>,
) -> Option<T> {
    let start = stream.checkpoint();
    let parsed = parse(stream);
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed
}

fn colors_spent(stream: &mut TokenStream) -> Option<ValueAst> {
    match_words(stream, &["color", "of", "mana", "spent", "to", "cast"]).then_some(())?;
    if !match_words(stream, &["this", "spell"]) {
        itself(stream)?;
    }
    Some(ValueAst::ColorsSpentToCast)
}

fn times_mutated(stream: &mut TokenStream) -> Option<ValueAst> {
    (stream.match_word("time") || stream.match_word("times")).then_some(())?;
    if !match_words(stream, &["this", "creature"]) {
        itself(stream)?;
    }
    match_words(stream, &["has", "mutated"]).then(|| ValueAst::Property {
        of: Box::new(NounPhraseAst::self_ref()),
        prop: ObjProperty::TimesMutated,
    })
}

pub(crate) fn skip_devoured(stream: &mut TokenStream) -> bool {
    attempt(stream, |stream| {
        itself(stream)?;
        stream.match_word("devoured").then_some(())
    })
    .or_else(|| {
        attempt(stream, |stream| {
            match_words(stream, &["devoured", "this", "way"]).then_some(())
        })
    })
    .is_some()
}

fn devoured(stream: &mut TokenStream) -> Option<ValueAst> {
    let phrase = crate::grammar::parse_noun_phrase(stream).ok()?;
    skip_devoured(stream).then(|| ValueAst::Devoured(Box::new(phrase)))
}

pub(crate) fn is_about_devoured(condition: &ConditionAst) -> bool {
    matches!(
        condition,
        ConditionAst::Compare {
            lhs: ValueAst::Devoured(_),
            ..
        }
    )
}

pub(crate) fn parse_devoured_one(stream: &mut TokenStream) -> Option<ConditionAst> {
    attempt(stream, |stream| {
        itself(stream)?;
        stream.match_word("devoured").then_some(())?;
        let phrase = crate::grammar::parse_noun_phrase(stream).ok()?;
        Some(ConditionAst::Compare {
            lhs: ValueAst::Devoured(Box::new(phrase)),
            cmp: mtg_ir::obj_ref::Cmp::GreaterOrEqual,
            rhs: ValueAst::Fixed(1),
        })
    })
}

pub(crate) fn parse_counted(stream: &mut TokenStream) -> Option<ValueAst> {
    attempt(stream, counters_on)
        .or_else(|| attempt(stream, colors_spent))
        .or_else(|| attempt(stream, creatures_blocking))
        .or_else(|| attempt(stream, crate::grammar::kicker::parse_time_kicked))
        .or_else(|| attempt(stream, times_mutated))
        .or_else(|| attempt(stream, devoured))
}

pub(crate) fn parse_number_of(stream: &mut TokenStream) -> Option<ValueAst> {
    attempt(stream, |stream| {
        match_words(stream, &["the", "number", "of"]).then_some(())?;
        attempt(stream, counters_on).or_else(|| times_mutated(stream))
    })
}

pub(crate) fn parse_remove_counters_cost(stream: &mut TokenStream) -> Option<CostAst> {
    attempt(stream, |stream| {
        stream.match_word("remove").then_some(())?;
        let count = crate::grammar::object_phrase::parse_value(stream).ok()?;
        let counter: CounterKind = parse_counter_kind(stream)?;
        let removed = (stream.match_word("counter") || stream.match_word("counters"))
            && stream.match_word("from")
            && stream.match_exact_token(&Token::SelfRef);
        removed.then_some(CostAst::RemoveCounters(counter, count))
    })
}

use crate::ast::{ConditionAst, ValueAst};
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;
use mtg_ir::continuous::CrewPower;
use mtg_ir::obj_ref::Cmp;

pub(super) fn block_or_crew(stream: &mut TokenStream) -> bool {
    let start = stream.checkpoint();
    let matched = stream.match_exact_token(&Token::Comma)
        && stream.match_word("block")
        && stream.match_exact_token(&Token::Comma)
        && match_words(stream, &["or", "crew", "vehicles"]);
    if !matched {
        stream.restore(start);
    }
    matched
}

pub(super) fn crews_as(stream: &mut TokenStream) -> Option<CrewPower> {
    let start = stream.checkpoint();
    let crews = |saddles, stations| CrewPower {
        crews: true,
        saddles,
        stations,
        ..CrewPower::default()
    };
    let kinds: [(&[&str], CrewPower); 4] = [
        (
            &["saddles", "mounts", "and", "crews", "vehicles"],
            crews(true, false),
        ),
        (
            &["crews", "vehicles", "and", "stations", "permanents"],
            crews(false, true),
        ),
        (&["crews", "vehicles"], crews(false, false)),
        (
            &["stations", "permanents"],
            CrewPower {
                stations: true,
                ..CrewPower::default()
            },
        ),
    ];
    let parsed = kinds
        .into_iter()
        .find(|(words, _)| match_words(stream, words))
        .and_then(|(_, kind)| {
            power_used(stream).map(|power| CrewPower {
                more: power.more,
                uses_toughness: power.uses_toughness,
                ..kind
            })
        });
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed
}

fn power_used(stream: &mut TokenStream) -> Option<CrewPower> {
    if match_words(
        stream,
        &[
            "using",
            "its",
            "toughness",
            "rather",
            "than",
            "its",
            "power",
        ],
    ) {
        return Some(CrewPower {
            uses_toughness: true,
            ..CrewPower::default()
        });
    }
    if !match_words(stream, &["as", "though", "its", "power", "were"]) {
        return None;
    }
    let Some(Token::Number(more)) = stream.peek_token().cloned() else {
        return None;
    };
    stream.next();
    stream.match_word("greater").then(|| CrewPower {
        more: i32::try_from(more).unwrap_or(i32::MAX),
        ..CrewPower::default()
    })
}

pub(super) fn crewed_by(stream: &mut TokenStream) -> Option<ConditionAst> {
    let start = stream.checkpoint();
    if match_words(stream, &["it", "was", "crewed", "by", "exactly"])
        && let Some(Token::Number(count)) = stream.peek_token().cloned()
    {
        stream.next();
        if stream.match_word("creatures") || stream.match_word("creature") {
            return Some(ConditionAst::Compare {
                lhs: ValueAst::EventAmount,
                cmp: Cmp::Equal,
                rhs: ValueAst::Fixed(count),
            });
        }
    }
    stream.restore(start);
    None
}

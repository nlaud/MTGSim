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
    let also_saddles = match_words(stream, &["saddles", "mounts", "and"]);
    let parsed = if match_words(stream, &["crews", "vehicles"]) {
        power_used(stream)
    } else {
        None
    };
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed.map(|power| CrewPower {
        also_saddles,
        ..power
    })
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

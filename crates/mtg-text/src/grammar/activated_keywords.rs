use crate::ast::{AbilityAst, CostAst, ValueAst};
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;
use mtg_ir::KeywordId;

fn parse_craft(stream: &mut TokenStream) -> Option<AbilityAst> {
    if !match_words(stream, &["craft", "with"]) {
        return None;
    }
    let count = match stream.peek_token() {
        Some(Token::Number(n)) => u32::try_from(*n).ok(),
        _ => (stream.peek_word() == Some("one")).then_some(1),
    };
    if count.is_some() {
        stream.next();
    }
    let min = count.unwrap_or(1);
    let max = (!match_words(stream, &["or", "more"])).then_some(min);
    let materials = match stream.peek_token() {
        Some(Token::Mana(_)) => None,
        _ => Some(crate::grammar::object_phrase::parse_noun_phrase(stream).ok()?),
    };
    let Some(Token::Mana(mana)) = stream.peek_token().cloned() else {
        return None;
    };
    stream.next();
    Some(AbilityAst::ActivatedKeyword {
        kind: KeywordId::Craft,
        value: None,
        cost: vec![
            CostAst::Mana(mana),
            CostAst::Craft {
                materials,
                min,
                max,
            },
        ],
    })
}

pub(crate) fn parse_activated_keyword(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    if let Some(craft) = parse_craft(stream) {
        return Some(craft);
    }
    stream.restore(start);
    let kind = [
        (
            &["commander", "ninjutsu"] as &[&str],
            KeywordId::CommanderNinjutsu,
        ),
        (&["ninjutsu"], KeywordId::Ninjutsu),
        (&["transmute"], KeywordId::Transmute),
        (&["transfigure"], KeywordId::Transfigure),
        (&["outlast"], KeywordId::Outlast),
        (&["aura", "swap"], KeywordId::AuraSwap),
        (&["reinforce"], KeywordId::Reinforce),
        (&["reconfigure"], KeywordId::Reconfigure),
        (&["unearth"], KeywordId::Unearth),
        (&["embalm"], KeywordId::Embalm),
        (&["eternalize"], KeywordId::Eternalize),
        (&["encore"], KeywordId::Encore),
        (&["level", "up"], KeywordId::LevelUp),
        (&["scavenge"], KeywordId::Scavenge),
    ]
    .into_iter()
    .find_map(|(words, kind)| match_words(stream, words).then_some(kind));
    let parsed = kind.and_then(|kind| parameters(stream, kind));
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed
}

fn parameters(stream: &mut TokenStream, kind: KeywordId) -> Option<AbilityAst> {
    let value = if kind != KeywordId::Reinforce {
        None
    } else if stream.match_exact_token(&Token::Variable('X')) {
        Some(ValueAst::Variable('X'))
    } else {
        Some(crate::grammar::parse_value(stream).ok()?)
    };
    let cost = if stream.match_exact_token(&Token::Minus) {
        crate::grammar::parse_costs(stream).ok()?
    } else if let Some(Token::Mana(mana)) = stream.peek_token().cloned() {
        stream.next();
        vec![CostAst::Mana(mana)]
    } else {
        return None;
    };
    Some(AbilityAst::ActivatedKeyword { kind, value, cost })
}

pub(crate) fn parse_activated_keyword_line(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    let ability = parse_activated_keyword(stream);
    let _ = stream.match_exact_token(&Token::Period);
    if ability.is_none() || stream.has_more() {
        stream.restore(start);
        return None;
    }
    ability
}

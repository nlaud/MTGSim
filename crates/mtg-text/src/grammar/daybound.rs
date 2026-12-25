use crate::ast::{
    AbilityAst, ConditionAst, EventPatternAst, NounPhraseAst, ReplacementEffectAst,
    ReplacementKindAst, StaticAbilityAst, ValueAst,
};
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;
use mtg_ir::PlayerStat;
use mtg_ir::obj_ref::Cmp;

pub(crate) fn day_or_night(stream: &mut TokenStream) -> Option<ConditionAst> {
    let stat = if match_words(stream, &["it's", "night"]) {
        PlayerStat::ItIsNight
    } else if match_words(stream, &["it's", "day"]) {
        PlayerStat::ItIsDay
    } else {
        return None;
    };
    Some(ConditionAst::Compare {
        lhs: ValueAst::PlayerStat(stat),
        cmp: Cmp::GreaterOrEqual,
        rhs: ValueAst::Fixed(1),
    })
}

pub(crate) fn day_night_changes(stream: &mut TokenStream) -> Option<EventPatternAst> {
    match_words(
        stream,
        &["day", "becomes", "night", "or", "night", "becomes", "day"],
    )
    .then_some(EventPatternAst::DayNightChanges)
}

pub(crate) fn becomes_day_as_it_enters(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    let named = match_words(stream, &["if", "it's", "neither", "day", "nor", "night"])
        && stream.match_exact_token(&Token::Comma)
        && match_words(stream, &["it", "becomes", "day", "as"])
        && (stream.match_exact_token(&Token::SelfRef)
            || match_words(stream, &["this", "creature"]))
        && stream.match_word("enters");
    if !named {
        stream.restore(start);
        return None;
    }
    let _ = match_words(stream, &["the", "battlefield"]);
    let _ = stream.match_exact_token(&Token::Period);
    Some(AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst::self_ref(),
        modifications: Vec::new(),
        condition: None,
        replacement: Some(ReplacementEffectAst {
            is_self: true,
            condition: None,
            kind: ReplacementKindAst::BecomesDay,
        }),
    }))
}

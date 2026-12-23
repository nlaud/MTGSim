use crate::ast::{
    AbilityAst, ConditionAst, ContinuousModificationAst, EventPatternAst, NounPhraseAst,
    ReplacementEffectAst, ReplacementKindAst, StaticAbilityAst, TriggerAst,
};
use crate::error::ParseError;
use crate::grammar::effect::grant::try_parse_granted_ability;
use crate::grammar::replacement::parse_enters_counters;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::{match_words, parse_triggered_body};
use crate::tokenize::Token;
use mtg_ir::KeywordId;
use mtg_ir::zone::ZoneKind;

const ESCAPED: ConditionAst = ConditionAst::WasCastFor(KeywordId::Escape);

pub(crate) fn parse_escapes_with(
    stream: &mut TokenStream,
) -> Result<Option<AbilityAst>, ParseError> {
    let start = stream.checkpoint();
    if !(stream.match_exact_token(&Token::SelfRef) && match_words(stream, &["escapes", "with"])) {
        stream.restore(start);
        return Ok(None);
    }
    if let Some(ability) = try_parse_granted_ability(stream)? {
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst::self_ref(),
            modifications: vec![ContinuousModificationAst::AddAbility(Box::new(ability))],
            condition: Some(ESCAPED),
            replacement: None,
        })));
    }
    let (counter, count) = parse_enters_counters(stream)?;
    let _ = stream.match_exact_token(&Token::Period);
    let counters = AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst::self_ref(),
        modifications: Vec::new(),
        condition: None,
        replacement: Some(ReplacementEffectAst {
            is_self: true,
            condition: Some(ESCAPED),
            kind: ReplacementKindAst::EntersWithCounters {
                filter: None,
                counter,
                count,
            },
        }),
    });
    if !match_words(stream, &["when", "it", "enters", "this", "way"]) {
        return Ok(Some(counters));
    }
    let _ = stream.match_exact_token(&Token::Comma);
    let entered = TriggerAst::When(EventPatternAst::ZoneChange {
        filter: NounPhraseAst::self_ref(),
        from: None,
        to: Some(ZoneKind::Battlefield),
    });
    let linked = parse_triggered_body(stream, entered, Some(ESCAPED))?;
    Ok(Some(AbilityAst::Multiple(vec![counters, linked])))
}

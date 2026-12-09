//! Parser for replacement effects that need their own grammar.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::effect::parse_for_each_value;
use crate::grammar::object_phrase::{
    parse_counter_kind, parse_noun_phrase, parse_value_expression,
};
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

/// Reads what follows "enters with": "a +1/+1 counter on it", "two shield counters",
/// "a +1/+1 counter on it for each other spell cast this turn",
/// "a number of stun counters equal to three minus X".
pub(crate) fn parse_enters_counters(
    stream: &mut TokenStream,
) -> Result<(mtg_ir::obj_ref::CounterKind, ValueAst), ParseError> {
    let cp_start = stream.checkpoint();
    if stream.match_word("a") && stream.match_word("number") && stream.match_word("of") {
        let Some(counter) = parse_counter_kind(stream) else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        };
        if !(stream.match_word("counters") || stream.match_word("counter")) {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        if stream.match_word("on")
            && !(stream.match_word("it") || stream.match_exact_token(&Token::SelfRef))
        {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        if !(stream.match_word("equal") && stream.match_word("to")) {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        let value = parse_value_expression(stream)?;
        return Ok((counter, value));
    }
    stream.restore(cp_start);
    let base = parse_value_expression(stream)?;
    // "enters with two additional counters" (rule 707.9e)
    let _ = stream.match_word("additional");
    let Some(counter) = parse_counter_kind(stream) else {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    };
    if !(stream.match_word("counters") || stream.match_word("counter")) {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    if stream.match_word("on")
        && !(stream.match_word("it") || stream.match_exact_token(&Token::SelfRef))
    {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    let cp_each = stream.checkpoint();
    if stream.match_word("for") && stream.match_word("each") {
        let per = parse_for_each_value(stream)?;
        let count = if base == ValueAst::Fixed(1) {
            per
        } else {
            ValueAst::Product(Box::new(base), Box::new(per))
        };
        return Ok((counter, count));
    }
    stream.restore(cp_each);
    Ok((counter, base))
}

/// Reads what follows "If a source would deal damage to": a player or a kind of permanent, then
/// "it deals double that damage instead", "it deals that much damage plus N instead" or
/// "prevent N of that damage" (rules 614.1a, 615.10).
pub(crate) fn parse_damage_replacement(
    stream: &mut TokenStream,
) -> Result<Option<AbilityAst>, ParseError> {
    Ok(parse_damage_replacement_inner(stream, false)?.map(|(ability, _)| ability))
}

/// The same clause as an effect that lasts this turn: "If a source would deal damage to you
/// this turn, it deals double that damage instead" (rules 614.3, 614.4). Returns the
/// replacement effect only when "this turn" was there.
pub(crate) fn parse_damage_replacement_this_turn(
    stream: &mut TokenStream,
) -> Result<Option<ReplacementEffectAst>, ParseError> {
    Ok(match parse_damage_replacement_inner(stream, true)? {
        Some((AbilityAst::Static(sa), true)) => sa.replacement,
        _ => None,
    })
}

/// Reads who or what would be dealt the damage: "you", "a permanent or player", or a kind of
/// creature. Any other recipient is not read, so that the card counts as unsupported instead
/// of having an effect that never applies.
fn parse_damage_recipient(stream: &mut TokenStream) -> Option<DamageTargetFilterAst> {
    if stream.match_word("you") {
        return Some(DamageTargetFilterAst::Player(SubjectAst::You));
    }
    let np = parse_noun_phrase(stream).ok()?;
    match &np.head {
        HeadNounAst::Creature | HeadNounAst::Subtype(_) => {
            Some(DamageTargetFilterAst::Creature(Some(np)))
        }
        HeadNounAst::CompoundOr(heads)
            if *heads == [HeadNounAst::Permanent, HeadNounAst::Player]
                && np.adjectives.is_empty()
                && np.qualifiers.is_empty() =>
        {
            Some(DamageTargetFilterAst::Any)
        }
        _ => None,
    }
}

/// Reads the optional "to that permanent or player" that repeats the recipient.
fn match_to_that_recipient(stream: &mut TokenStream, target: &DamageTargetFilterAst) -> bool {
    *target != DamageTargetFilterAst::Any
        || !stream.match_word("to")
        || ["that", "permanent", "or", "player"]
            .iter()
            .all(|word| stream.match_word(word))
}

fn parse_damage_replacement_inner(
    stream: &mut TokenStream,
    allow_this_turn: bool,
) -> Result<Option<(AbilityAst, bool)>, ParseError> {
    let cp = stream.checkpoint();
    let Some(target) = parse_damage_recipient(stream) else {
        stream.restore(cp);
        return Ok(None);
    };
    let this_turn = allow_this_turn && stream.match_word("this") && stream.match_word("turn");
    let _ = stream.match_exact_token(&Token::Comma);
    let modification = if stream.match_word("prevent") {
        let amount = parse_value_expression(stream)?;
        if !(stream.match_word("of") && stream.match_word("that") && stream.match_word("damage")) {
            stream.restore(cp);
            return Ok(None);
        }
        DamageModificationAst::Reduce(amount)
    } else if (stream.match_word("it")
        || (stream.match_word("that") && stream.match_word("source")))
        && stream.match_word("deals")
    {
        if (stream.match_word("double") || stream.match_word("twice"))
            && stream.match_word("that")
            && stream.match_word("damage")
            && match_to_that_recipient(stream, &target)
            && stream.match_word("instead")
        {
            DamageModificationAst::Double
        } else if stream.match_word("that")
            && stream.match_word("much")
            && stream.match_word("damage")
            && stream.match_word("plus")
        {
            let amount = parse_value_expression(stream)?;
            if !(match_to_that_recipient(stream, &target) && stream.match_word("instead")) {
                stream.restore(cp);
                return Ok(None);
            }
            DamageModificationAst::Add(amount)
        } else {
            stream.restore(cp);
            return Ok(None);
        }
    } else {
        stream.restore(cp);
        return Ok(None);
    };
    let _ = stream.match_exact_token(&Token::Period);
    Ok(Some((
        AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst::self_ref(),
            modifications: Vec::new(),
            condition: None,
            replacement: Some(ReplacementEffectAst {
                is_self: false,
                condition: None,
                kind: ReplacementKindAst::Damage {
                    source_filter: None,
                    target_filter: Some(target),
                    is_combat: None,
                    modification,
                },
            }),
        }),
        this_turn,
    )))
}

/// Reads "<np> would enter [the battlefield] under an opponent's control, it enters under your
/// control instead" after "If" (rule 616.1b).
pub(crate) fn parse_enters_under_control(
    stream: &mut TokenStream,
) -> Result<Option<AbilityAst>, ParseError> {
    let cp = stream.checkpoint();
    let Ok(np) = parse_noun_phrase(stream) else {
        stream.restore(cp);
        return Ok(None);
    };
    let _ = stream.match_word("a") || stream.match_word("an");
    let ok = stream.match_word("would")
        && stream.match_word("enter")
        && {
            if stream.match_word("the") {
                let _ = stream.match_word("battlefield");
            }
            true
        }
        && stream.match_word("under")
        && stream.match_word("an")
        && stream.match_word("opponent's")
        && stream.match_word("control")
        && {
            let _ = stream.match_exact_token(&Token::Comma);
            true
        }
        && stream.match_word("it")
        && stream.match_word("enters")
        && stream.match_word("under")
        && stream.match_word("your")
        && stream.match_word("control")
        && stream.match_word("instead");
    if !ok {
        stream.restore(cp);
        return Ok(None);
    }
    let _ = stream.match_exact_token(&Token::Period);
    Ok(Some(AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst::self_ref(),
        modifications: Vec::new(),
        condition: None,
        replacement: Some(ReplacementEffectAst {
            is_self: false,
            condition: None,
            kind: ReplacementKindAst::EntersUnderYourControl { filter: Some(np) },
        }),
    })))
}

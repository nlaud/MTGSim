//! Parser for the counter verb family.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::{parse_counter_kind, parse_noun_phrase, parse_value};
use crate::grammar::stream::TokenStream;

pub(crate) fn parse_put_counters(stream: &mut TokenStream) -> Result<VerbAst, ParseError> {
    // "Put a name sticker on a creature you own" (rule 123.3)
    let cp_sticker = stream.checkpoint();
    if stream.match_word("a") || stream.match_word("an") {
        use mtg_ir::sticker::StickerClass;
        let class = if stream.match_word("name") {
            StickerClass::Name
        } else if stream.match_word("ability") {
            StickerClass::Ability
        } else if stream.match_word("art") {
            StickerClass::Art
        } else if stream.match_word("power")
            && stream.match_word("and")
            && stream.match_word("toughness")
        {
            StickerClass::PowerToughness
        } else {
            StickerClass::Any
        };
        if stream.match_word("sticker") && stream.match_word("on") {
            let target = parse_noun_phrase(stream)?;
            // "you own": the engine only offers permanents the player owns (rule 123.3b).
            let _ = stream.match_word("you");
            let _ = stream.match_word("own");
            return Ok(VerbAst::PutSticker { class, target });
        }
    }
    stream.restore(cp_sticker);
    // "Put its counters on target creature" (rules 122.8 and 122.9)
    let cp_its = stream.checkpoint();
    if stream.match_word("its") && stream.match_word("counters") && stream.match_word("on") {
        let to = parse_noun_phrase(stream)?;
        return Ok(VerbAst::MoveAllCounters { to });
    }
    stream.restore(cp_its);
    // Example: "Put a +1/+1 counter on target creature"
    let count = parse_value(stream)?;
    let Some(counter_kind) = parse_counter_kind(stream) else {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    };
    if !(stream.match_word("counters") || stream.match_word("counter")) {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    if !stream.match_word("on") {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    let target = parse_noun_phrase(stream)?;

    Ok(VerbAst::PutCounters {
        target,
        counter: counter_kind,
        count,
    })
}

/// "Remove a +1/+1 counter from target creature" (rule 122.1).
pub(crate) fn parse_remove_counters(stream: &mut TokenStream) -> Result<VerbAst, ParseError> {
    let count = parse_value(stream)?;
    let Some(counter) = parse_counter_kind(stream) else {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    };
    if !(stream.match_word("counters") || stream.match_word("counter"))
        || !stream.match_word("from")
    {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    let target = parse_noun_phrase(stream)?;
    Ok(VerbAst::RemoveCounters {
        target,
        counter,
        count,
    })
}

/// "Move a +1/+1 counter from this creature onto target creature" (rule 122.5).
pub(crate) fn parse_move_counters(stream: &mut TokenStream) -> Result<VerbAst, ParseError> {
    let count = parse_value(stream)?;
    let Some(counter) = parse_counter_kind(stream) else {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    };
    if !(stream.match_word("counters") || stream.match_word("counter"))
        || !stream.match_word("from")
    {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    let from = parse_noun_phrase(stream)?;
    if !(stream.match_word("onto") || stream.match_word("to")) {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    let to = parse_noun_phrase(stream)?;
    Ok(VerbAst::MoveCounters {
        from,
        to,
        counter,
        count,
    })
}

// The five colors, in order.

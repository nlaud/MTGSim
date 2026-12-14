use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::{parse_counter_kind, parse_noun_phrase, parse_value};
use crate::grammar::stream::TokenStream;

pub(crate) fn parse_put_counters(stream: &mut TokenStream) -> Result<VerbAst, ParseError> {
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
            let _ = stream.match_word("you");
            let _ = stream.match_word("own");
            return Ok(VerbAst::PutSticker { class, target });
        }
    }
    stream.restore(cp_sticker);
    let cp_its = stream.checkpoint();
    if stream.match_word("its") && stream.match_word("counters") && stream.match_word("on") {
        let to = parse_noun_phrase(stream)?;
        return Ok(VerbAst::MoveAllCounters { to });
    }
    stream.restore(cp_its);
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

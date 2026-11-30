//! Parser for the counter verb family.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::{parse_counter_kind, parse_noun_phrase, parse_value};
use crate::grammar::stream::TokenStream;

pub(crate) fn parse_put_counters(stream: &mut TokenStream) -> Result<VerbAst, ParseError> {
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

// The five colors, in order.

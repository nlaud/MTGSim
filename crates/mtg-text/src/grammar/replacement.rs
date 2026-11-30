//! Parser for replacement effects that need their own grammar.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::effect::parse_for_each_value;
use crate::grammar::object_phrase::{parse_counter_kind, parse_value_expression};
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

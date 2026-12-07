//! Parser for conditions: "as long as", "unless" and "if".

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

/// Parses a condition after "as long as", "unless" or "if".
pub fn parse_condition(stream: &mut TokenStream) -> Result<ConditionAst, ParseError> {
    let cp = stream.checkpoint();

    // "it's your turn"
    if stream.match_word("it's") || (stream.match_word("it") && stream.match_word("is")) {
        if stream.match_word("your") && stream.match_word("turn") {
            return Ok(ConditionAst::YourTurn);
        }
        stream.restore(cp);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    stream.restore(cp);

    // "it targets <noun phrase>"
    if stream.match_word("it") && stream.match_word("targets") {
        let np = parse_noun_phrase(stream)?;
        return Ok(ConditionAst::TargetsMatch(np));
    }
    stream.restore(cp);

    // "an opponent controls no <noun phrase>"
    if stream.match_word("an") && stream.match_word("opponent") && stream.match_word("controls") {
        if stream.match_word("no") {
            let mut filter = parse_noun_phrase(stream)?;
            filter.qualifiers.push(QualifierAst::AnOpponentControls);
            return Ok(ConditionAst::ControlCount {
                filter,
                cmp: mtg_ir::obj_ref::Cmp::Equal,
                count: ValueAst::Fixed(0),
            });
        }
        stream.restore(cp);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    stream.restore(cp);

    // "you control <noun phrase>" / "you control N or more <noun phrase>"
    if stream.match_word("you") && stream.match_word("control") {
        if stream.match_word("no") {
            let filter = parse_noun_phrase(stream)?;
            return Ok(ConditionAst::ControlCount {
                filter,
                cmp: mtg_ir::obj_ref::Cmp::Equal,
                count: ValueAst::Fixed(0),
            });
        }
        let cp_count = stream.checkpoint();
        if let Some(Token::Number(n)) = stream.peek_token().cloned() {
            stream.next();
            if stream.match_word("or") && stream.match_word("more") {
                let filter = parse_noun_phrase(stream)?;
                return Ok(ConditionAst::ControlCount {
                    filter,
                    cmp: mtg_ir::obj_ref::Cmp::GreaterOrEqual,
                    count: ValueAst::Fixed(n),
                });
            }
            stream.restore(cp_count);
        }
        let np = parse_noun_phrase(stream)?;
        return Ok(ConditionAst::YouControl(np));
    }
    stream.restore(cp);

    // "you have N or more life"
    if stream.match_word("you") && stream.match_word("have") {
        let value = crate::grammar::object_phrase::parse_value(stream)?;
        let cmp = if stream.match_word("or") {
            if stream.match_word("more") || stream.match_word("greater") {
                mtg_ir::obj_ref::Cmp::GreaterOrEqual
            } else if stream.match_word("less") || stream.match_word("fewer") {
                mtg_ir::obj_ref::Cmp::LessOrEqual
            } else {
                return Err(ParseError::Unparsed(stream.remaining_span()));
            }
        } else {
            mtg_ir::obj_ref::Cmp::Equal
        };
        if stream.match_word("life") {
            return Ok(ConditionAst::LifeTotal { cmp, value });
        }
        stream.restore(cp);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    stream.restore(cp);

    // "you attacked this turn"
    if stream.match_word("you")
        && stream.match_word("attacked")
        && stream.match_word("this")
        && stream.match_word("turn")
    {
        return Ok(ConditionAst::AttackedThisTurn);
    }
    stream.restore(cp);

    // "it had to attack" / "~ had to attack"
    if (stream.match_word("it") || stream.match_exact_token(&Token::SelfRef))
        && stream.match_word("had")
        && stream.match_word("to")
        && stream.match_word("attack")
    {
        let _ = stream.match_word("this") && stream.match_word("combat");
        return Ok(ConditionAst::HadToAttack);
    }
    stream.restore(cp);

    // "it was kicked" / "~ was kicked"
    if (stream.match_word("it") || stream.match_exact_token(&Token::SelfRef))
        && stream.match_word("was")
        && stream.match_word("kicked")
    {
        return Ok(ConditionAst::WasKicked);
    }
    stream.restore(cp);

    // "it has a shield counter on it"
    if stream.match_exact_token(&Token::SelfRef) || stream.match_word("it") {
        if (stream.match_word("has") || stream.match_word("have"))
            && (stream.match_word("a") || stream.match_word("an"))
        {
            if let Some(counter) = crate::grammar::object_phrase::parse_counter_kind(stream) {
                if stream.match_word("counter")
                    && stream.match_word("on")
                    && (stream.match_exact_token(&Token::SelfRef) || stream.match_word("it"))
                {
                    return Ok(ConditionAst::HasCounter { counter });
                }
            }
        }
    }
    stream.restore(cp);
    Err(ParseError::Unparsed(stream.remaining_span()))
}

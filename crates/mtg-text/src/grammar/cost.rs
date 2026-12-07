//! Parser for activated ability costs and additional casting costs.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value};
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;
use mtg_ir::obj_ref::CounterKind;

pub fn parse_costs(stream: &mut TokenStream) -> Result<Vec<CostAst>, ParseError> {
    let mut costs = Vec::new();

    while stream.has_more() {
        if stream.peek_token() == Some(&Token::Colon) {
            break;
        }

        if stream.match_exact_token(&Token::TapSymbol) {
            costs.push(CostAst::Tap);
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        if stream.match_exact_token(&Token::UntapSymbol) {
            costs.push(CostAst::Untap);
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        // Loyalty with brackets: [+N], [-N], [0]
        if stream.match_exact_token(&Token::Symbol('[')) {
            let sign = if stream.match_exact_token(&Token::Plus) {
                1
            } else if stream.match_exact_token(&Token::Minus) {
                -1
            } else {
                1
            };
            if let Some(Token::Number(n)) = stream.peek_token() {
                let val = *n;
                stream.next();
                let _ = stream.match_exact_token(&Token::Symbol(']'));
                costs.push(CostAst::Loyalty(sign * val));
                let _ = stream.match_exact_token(&Token::Comma);
                continue;
            }
        }

        // Loyalty without brackets: +N, -N
        if stream.match_exact_token(&Token::Plus) {
            if let Some(Token::Number(n)) = stream.peek_token() {
                let val = *n;
                stream.next();
                costs.push(CostAst::Loyalty(val));
                let _ = stream.match_exact_token(&Token::Comma);
                continue;
            }
        }

        if stream.match_exact_token(&Token::Minus) {
            if let Some(Token::Number(n)) = stream.peek_token() {
                let val = *n;
                stream.next();
                costs.push(CostAst::Loyalty(-val));
                let _ = stream.match_exact_token(&Token::Comma);
                continue;
            }
        }

        // Loyalty 0 before colon
        if stream.peek_token() == Some(&Token::Number(0)) {
            let next = stream.peek_at(1).map(|t| &t.token);
            if next == Some(&Token::Colon) || next == Some(&Token::Comma) {
                stream.next();
                costs.push(CostAst::Loyalty(0));
                let _ = stream.match_exact_token(&Token::Comma);
                continue;
            }
        }

        if let Some(Token::Mana(cost)) = stream.peek_token() {
            let mc = cost.clone();
            stream.next();
            costs.push(CostAst::Mana(mc));
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        // "{E}{E}" and "{TK}{TK}": one counter per symbol (rules 107.14 and 107.17a).
        if let Some(Token::Word(w)) = stream.peek_token() {
            let symbols = w.to_lowercase();
            let kind = if symbols.starts_with("{tk}") {
                (CounterKind::Ticket, "{tk}")
            } else {
                (CounterKind::Energy, "{e}")
            };
            let count = symbols.matches(kind.1).count();
            if count > 0 && symbols.replace(kind.1, "").is_empty() {
                stream.next();
                costs.push(CostAst::PayPlayerCounters(
                    kind.0,
                    ValueAst::Fixed(count as i64),
                ));
                let _ = stream.match_exact_token(&Token::Comma);
                continue;
            }
        }

        // "Exile ~ from your graveyard" (rule 113.6j)
        let cp_exile = stream.checkpoint();
        if stream.match_word("exile")
            && stream.match_exact_token(&Token::SelfRef)
            && stream.match_word("from")
            && stream.match_word("your")
            && stream.match_word("graveyard")
        {
            costs.push(CostAst::ExileSelfFromGraveyard);
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }
        stream.restore(cp_exile);

        if stream.match_word("sacrifice") {
            if stream.match_exact_token(&Token::SelfRef) {
                costs.push(CostAst::SacrificeSelf);
            } else if stream.match_exact_token(&Token::GranterRef) {
                costs.push(CostAst::SacrificeGranter);
            } else {
                let np = parse_noun_phrase(stream)?;
                costs.push(CostAst::Sacrifice(np));
            }
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        if stream.match_word("pay") {
            let _ = stream.match_word("life");
            let amt = parse_value(stream)?;
            let _ = stream.match_word("life");
            costs.push(CostAst::PayLife(amt));
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        if stream.match_word("discard") {
            let amt = if stream.match_word("a") || stream.match_word("an") {
                ValueAst::Fixed(1)
            } else {
                parse_value(stream)?
            };
            let _ = stream.match_word("card") || stream.match_word("cards");
            costs.push(CostAst::Discard(amt));
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        if stream.match_word("kicker") {
            if let Some(Token::Mana(mc)) = stream.peek_token() {
                let cost = mc.clone();
                stream.next();
                costs.push(CostAst::Kicker(cost));
                let _ = stream.match_exact_token(&Token::Comma);
                continue;
            }
        }

        if stream.match_word("flashback") {
            if let Some(Token::Mana(mc)) = stream.peek_token() {
                let cost = mc.clone();
                stream.next();
                costs.push(CostAst::Flashback(cost));
                let _ = stream.match_exact_token(&Token::Comma);
                continue;
            }
        }

        break;
    }

    if costs.is_empty() {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }

    Ok(costs)
}

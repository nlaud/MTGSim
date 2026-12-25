use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value, parse_value_expression};
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;
use mtg_ir::cost::HandCardAction;
use mtg_ir::obj_ref::CounterKind;

fn parse_hand_card(stream: &mut TokenStream) -> Option<NounPhraseAst> {
    let start = stream.checkpoint();
    let what = (stream.match_word("a") || stream.match_word("an"))
        .then(|| parse_noun_phrase(stream).ok())
        .flatten()
        .filter(|what| what.head == HeadNounAst::Card && !what.adjectives.is_empty());
    if what.is_none() {
        stream.restore(start);
    }
    what
}

fn parse_tap_untapped(stream: &mut TokenStream) -> Option<CostAst> {
    let start = stream.checkpoint();
    let cost = (|| {
        if !stream.match_word("tap") {
            return None;
        }
        let another = stream.match_word("another");
        let count = if another || stream.match_word("an") {
            1
        } else {
            let count = stream.peek_token().and_then(Token::as_amount)?;
            stream.next();
            count
        };
        let another = another || stream.match_word("other");
        if !stream.match_word("untapped") {
            return None;
        }
        let mut what = parse_noun_phrase(stream).ok()?;
        if another {
            what.determiner = Some(DeterminerAst::Another);
        }
        what.qualifiers
            .contains(&QualifierAst::YouControl)
            .then_some(CostAst::TapUntapped { count, what })
    })();
    if cost.is_none() {
        stream.restore(start);
    }
    cost
}

fn parse_exile_from_hand(stream: &mut TokenStream) -> Option<CostAst> {
    let start = stream.checkpoint();
    if stream.match_word("exile")
        && let Some(what) = parse_hand_card(stream)
        && match_words(stream, &["from", "your", "hand"])
    {
        return Some(CostAst::HandCard {
            what,
            action: HandCardAction::Exile,
        });
    }
    stream.restore(start);
    None
}

pub(crate) fn parse_return_cost(stream: &mut TokenStream) -> Option<CostAst> {
    let start = stream.checkpoint();
    let cost = (|| {
        if !stream.match_word("return") {
            return None;
        }
        let count = stream
            .peek_token()
            .and_then(Token::as_amount)
            .filter(|count| *count > 1);
        if count.is_some() {
            stream.next();
        }
        let what = parse_noun_phrase(stream).ok()?;
        let yours = what.qualifiers.contains(&QualifierAst::YouControl);
        let of_owner = stream.match_word("to")
            && (stream.match_word("its") || stream.match_word("their"))
            && match_words(stream, &["owner's", "hand"]);
        (yours && of_owner).then(|| CostAst::ReturnToHand {
            count: count.unwrap_or(1),
            what,
        })
    })();
    if cost.is_none() {
        stream.restore(start);
    }
    cost
}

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

        let cp_exert = stream.checkpoint();
        if stream.match_word("exert")
            && (stream.match_exact_token(&Token::SelfRef)
                || (stream.match_word("this")
                    && (stream.match_word("creature") || stream.match_word("permanent"))))
        {
            costs.push(CostAst::ExertSelf);
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }
        stream.restore(cp_exert);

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

        if stream.peek_token() == Some(&Token::Number(0)) {
            let next = stream.peek_at(1).map(|t| &t.token);
            if next == Some(&Token::Colon) || next == Some(&Token::Comma) {
                stream.next();
                costs.push(CostAst::Loyalty(0));
                let _ = stream.match_exact_token(&Token::Comma);
                continue;
            }
        }

        if let Some(cost) = crate::grammar::keyword_cost::parse_keyword_cost(stream) {
            costs.push(cost);
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        if let Some(Token::Mana(cost)) = stream.peek_token() {
            let mc = cost.clone();
            stream.next();
            costs.push(CostAst::Mana(mc));
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        let before_symbols = stream.checkpoint();
        let times = if stream.match_word("pay") {
            crate::grammar::parse_value(stream).ok()
        } else {
            None
        };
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
                    times.unwrap_or(ValueAst::Fixed(count as i64)),
                ));
                let _ = stream.match_exact_token(&Token::Comma);
                continue;
            }
        }
        stream.restore(before_symbols);

        if let Some(cost) = crate::grammar::counted::parse_remove_counters_cost(stream) {
            costs.push(cost);
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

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
                let count = stream
                    .peek_token()
                    .and_then(Token::as_amount)
                    .filter(|count| *count > 1);
                if count.is_some() {
                    stream.next();
                }
                costs.push(CostAst::Sacrifice {
                    count: count.unwrap_or(1),
                    what: parse_noun_phrase(stream)?,
                });
            }
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        if stream.match_word("pay") {
            let amt = if match_words(stream, &["life", "equal", "to"]) {
                parse_value_expression(stream)?
            } else {
                parse_value(stream)?
            };
            let _ = stream.match_word("life");
            costs.push(CostAst::PayLife(amt));
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        let cp_reveal = stream.checkpoint();
        if stream.match_word("reveal")
            && (stream.match_exact_token(&Token::SelfRef)
                || stream.match_word("this") && stream.match_word("card"))
            && stream.match_word("from")
            && stream.match_word("your")
            && stream.match_word("hand")
        {
            costs.push(CostAst::RevealSelfFromHand);
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }
        stream.restore(cp_reveal);

        if stream.match_word("reveal")
            && let Some(what) = parse_hand_card(stream)
            && match_words(stream, &["in", "your", "hand"])
        {
            costs.push(CostAst::HandCard {
                what,
                action: HandCardAction::Reveal,
            });
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }
        stream.restore(cp_reveal);

        if let Some(cost) = parse_tap_untapped(stream).or_else(|| parse_exile_from_hand(stream)) {
            costs.push(cost);
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        if let Some(cost) = parse_return_cost(stream) {
            costs.push(cost);
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        if stream.match_word("mill") {
            let amt = if stream.match_word("a") || stream.match_word("an") {
                1
            } else {
                match parse_value(stream)? {
                    ValueAst::Fixed(n) if n >= 0 => n as u32,
                    _ => return Err(ParseError::Unparsed(stream.remaining_span())),
                }
            };
            if !(stream.match_word("card") || stream.match_word("cards")) {
                return Err(ParseError::Unparsed(stream.remaining_span()));
            }
            costs.push(CostAst::Mill(amt));
            let _ = stream.match_exact_token(&Token::Comma);
            continue;
        }

        if stream.match_word("discard") {
            let cp_self = stream.checkpoint();
            if stream.match_exact_token(&Token::SelfRef)
                || (stream.match_word("this") && stream.match_word("card"))
            {
                costs.push(CostAst::DiscardSelf);
                let _ = stream.match_exact_token(&Token::Comma);
                continue;
            }
            stream.restore(cp_self);
            if let Some(what) = parse_hand_card(stream) {
                costs.push(CostAst::HandCard {
                    what,
                    action: HandCardAction::Discard,
                });
                let _ = stream.match_exact_token(&Token::Comma);
                continue;
            }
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

        break;
    }

    if costs.is_empty() {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }

    Ok(costs)
}

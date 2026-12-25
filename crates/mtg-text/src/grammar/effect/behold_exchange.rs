use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;
use mtg_ir::zone::ZoneKind;

fn parse_zone_word(stream: &mut TokenStream) -> Option<ZoneKind> {
    if stream.match_word("hand") {
        Some(ZoneKind::Hand)
    } else if stream.match_word("graveyard") {
        Some(ZoneKind::Graveyard)
    } else if stream.match_word("library") {
        Some(ZoneKind::Library)
    } else {
        None
    }
}

pub(crate) fn parse_behold_cost(stream: &mut TokenStream) -> Option<CostAst> {
    let cp = stream.checkpoint();
    let optional = stream.match_word("you") && stream.match_word("may");
    if !optional {
        stream.restore(cp);
    }
    if !stream.match_word("behold") {
        stream.restore(cp);
        return None;
    }
    let Ok(quality) = parse_noun_phrase(stream) else {
        stream.restore(cp);
        return None;
    };
    let or_pay = if optional {
        None
    } else if stream.match_word("or")
        && stream.match_word("pay")
        && let Some(Token::Mana(mc)) = stream.peek_token().cloned()
    {
        stream.next();
        Some(mc)
    } else {
        stream.restore(cp);
        return None;
    };
    Some(CostAst::Behold {
        quality: Box::new(quality),
        or_pay,
    })
}

pub(crate) fn parse_exchange_verb(
    stream: &mut TokenStream,
    subject: &SubjectAst,
) -> Result<Option<VerbAst>, ParseError> {
    let cp = stream.checkpoint();
    if !(stream.match_word("exchange") || stream.match_word("exchanges")) {
        return Ok(None);
    }
    if stream.match_word("control") && stream.match_word("of") {
        let first = parse_noun_phrase(stream)?;
        if stream.match_word("and") {
            let second = parse_noun_phrase(stream)?;
            return Ok(Some(VerbAst::ExchangeControl { first, second }));
        }
        return Ok(Some(VerbAst::ExchangeControl {
            first,
            second: NounPhraseAst {
                determiner: None,
                head: HeadNounAst::It,
                adjectives: Vec::new(),
                qualifiers: Vec::new(),
            },
        }));
    }
    if stream.match_word("life") && stream.match_word("totals") {
        let other = if !stream.match_word("with") {
            None
        } else if stream.match_word("target") && stream.match_word("opponent") {
            Some(SubjectAst::TargetOpponent)
        } else if stream.match_word("that") && stream.match_word("player") {
            Some(SubjectAst::ThatPlayer)
        } else {
            None
        };
        let Some(other) = other else {
            stream.restore(cp);
            return Ok(None);
        };
        return Ok(Some(VerbAst::ExchangeLifeTotals {
            first: subject.clone(),
            second: other,
        }));
    }

    if !stream.match_word("your") {
        stream.restore(cp);
        return Ok(None);
    }
    let cp_your = stream.checkpoint();
    if stream.match_word("life")
        && stream.match_word("total")
        && stream.match_word("with")
        && stream.match_exact_token(&Token::SelfRef)
        && stream.match_word("'s")
        && stream.match_word("toughness")
    {
        return Ok(Some(VerbAst::ExchangeLifeWithToughness {
            player: SubjectAst::You,
            target: NounPhraseAst::self_ref(),
        }));
    }
    stream.restore(cp_your);
    if let Some(first) = parse_zone_word(stream)
        && stream.match_word("and")
        && let Some(second) = parse_zone_word(stream)
    {
        return Ok(Some(VerbAst::ExchangeZones {
            player: SubjectAst::You,
            first,
            second,
        }));
    }
    stream.restore(cp);
    Ok(None)
}

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;
use mtg_ir::KeywordAction;
use mtg_ir::mana::ManaCost;

const ACTION_EVENTS: [(&[&str], KeywordAction); 11] = [
    (&["open", "an", "attraction"], KeywordAction::OpenAttraction),
    (&["manifest", "dread"], KeywordAction::ManifestDread),
    (&["collect", "evidence"], KeywordAction::CollectEvidence),
    (&["forage"], KeywordAction::Forage),
    (&["discover"], KeywordAction::Discover),
    (&["blight"], KeywordAction::Blight),
    (&["airbend"], KeywordAction::Airbend),
    (&["earthbend"], KeywordAction::Earthbend),
    (&["waterbend"], KeywordAction::Waterbend),
    (&["firebend"], KeywordAction::Firebend),
    (&["give", "a", "gift"], KeywordAction::GiveGift),
];

pub(crate) fn parse_keyword_action_event(stream: &mut TokenStream) -> Option<KeywordAction> {
    ACTION_EVENTS
        .iter()
        .find(|(words, _)| match_words(stream, words))
        .map(|(_, action)| *action)
}

fn match_mana(stream: &mut TokenStream) -> Option<ManaCost> {
    let Some(Token::Mana(cost)) = stream.peek_token().cloned() else {
        return None;
    };
    stream.next();
    (cost.x == 0).then_some(cost)
}

fn match_fixed_amount(stream: &mut TokenStream) -> Option<u32> {
    let amount = stream.peek_token()?.as_amount()?;
    stream.next();
    u32::try_from(amount).ok()
}

pub(crate) fn parse_keyword_cost(stream: &mut TokenStream) -> Option<CostAst> {
    let cp = stream.checkpoint();
    let cost = if match_words(stream, &["collect", "evidence"]) {
        match_fixed_amount(stream).map(CostAst::CollectEvidence)
    } else if stream.match_word("forage") {
        Some(CostAst::Forage)
    } else if stream.match_word("exile") {
        match_fixed_amount(stream)
            .filter(|_| match_words(stream, &["other", "cards", "from", "your", "graveyard"]))
            .map(CostAst::ExileOthersFromGraveyard)
    } else if stream.match_word("blight") {
        match_fixed_amount(stream).map(CostAst::Blight)
    } else if stream.match_word("waterbend") {
        match_mana(stream).map(CostAst::Waterbend)
    } else {
        None
    };
    if cost.is_none() {
        stream.restore(cp);
    }
    cost
}

pub(crate) fn parse_optional_keyword_cost(stream: &mut TokenStream) -> Option<CostAst> {
    let cp = stream.checkpoint();
    let may = match_words(stream, &["you", "may"]);
    let cost = parse_keyword_cost(stream);
    let or_pay = if may {
        None
    } else {
        match_words(stream, &["or", "pay"])
            .then(|| match_mana(stream))
            .flatten()
    };
    match cost {
        Some(cost) if may || or_pay.is_some() => Some(CostAst::Optional {
            cost: Box::new(cost),
            or_pay,
        }),
        _ => {
            stream.restore(cp);
            None
        }
    }
}

fn parse_payment(stream: &mut TokenStream) -> Option<CostAst> {
    if let Some(cost) = parse_keyword_cost(stream) {
        return Some(cost);
    }
    if !stream.match_word("pay") {
        return None;
    }
    if matches!(stream.peek_token(), Some(Token::Mana(_))) {
        return match_mana(stream).map(CostAst::Mana);
    }
    let amount = crate::grammar::object_phrase::parse_value(stream).ok()?;
    stream
        .match_word("life")
        .then_some(CostAst::PayLife(amount))
}

pub(crate) fn is_payment(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    let ends = parse_payment(stream).is_some()
        && (!stream.has_more() || stream.peek_token() == Some(&Token::Period));
    stream.restore(cp);
    ends
}

pub(crate) fn parse_may_pay_sentence(
    stream: &mut TokenStream,
) -> Result<Option<SentenceAst>, ParseError> {
    let cp = stream.checkpoint();
    let cost = match_words(stream, &["you", "may"])
        .then(|| parse_payment(stream))
        .flatten();
    let Some(cost) = cost else {
        stream.restore(cp);
        return Ok(None);
    };
    let ended = stream.match_exact_token(&Token::Period);
    let cp_paid = stream.checkpoint();
    let inner = if match_words(stream, &["if", "you", "do"]) {
        let _ = stream.match_exact_token(&Token::Comma);
        Some(crate::grammar::effect::parse_sentence(stream)?)
    } else if match_words(stream, &["when", "you", "do"]) {
        stream.restore(cp_paid);
        Some(crate::grammar::effect::parse_sentence(stream)?)
    } else if !matches!(cost, CostAst::Mana(_) | CostAst::PayLife(_))
        && (ended || !stream.has_more())
    {
        Some(SentenceAst {
            verbs: Vec::new(),
            for_each: None,
            where_x: None,
        })
    } else {
        None
    };
    let Some(inner) = inner else {
        stream.restore(cp);
        return Ok(None);
    };
    Ok(Some(SentenceAst {
        verbs: vec![VerbAst::UnlessPays {
            cost: vec![cost],
            sentence: Box::new(inner),
            if_paid: true,
        }],
        for_each: None,
        where_x: None,
    }))
}

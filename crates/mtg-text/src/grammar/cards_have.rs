use crate::ast::{
    AbilityAst, AdjectiveAst, ConditionAst, ContinuousModificationAst, CostAst, DeterminerAst,
    KeywordAbilityAst, NounPhraseAst, StaticAbilityAst, VerbAst,
};
use crate::grammar::activated_keywords::parse_activated_keyword;
use crate::grammar::cycling::parse_cycling;
use crate::grammar::keyword_ability::spell_gains;
use crate::grammar::object_phrase::{parse_noun_phrase, try_parse_adjective};
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;
use mtg_ir::KeywordId;
use mtg_ir::zone::ZoneKind;

struct CardsAst {
    phrase: NounPhraseAst,
    zone: Option<ZoneKind>,
    of_each_player: bool,
}

pub(crate) fn parse_static(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    let parsed = static_grant(stream);
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed
}

fn static_grant(stream: &mut TokenStream) -> Option<AbilityAst> {
    let condition = match_words(stream, &["during", "your", "turn"]).then(|| {
        let _ = stream.match_exact_token(&Token::Comma);
        ConditionAst::YourTurn
    });
    let mut cards = cards(stream)?;
    let of_each = matches!(cards.phrase.determiner, Some(DeterminerAst::Each));
    let of_all = cards.phrase.determiner.is_none();
    if !of_each && !of_all {
        return None;
    }
    cards.phrase.determiner = Some(DeterminerAst::Each);
    let verbs: &[&str] = if of_all { &["have"] } else { &["has", "have"] };
    let abilities = granted(stream, verbs, false)?;
    if stream.has_more() {
        return None;
    }
    Some(AbilityAst::Static(StaticAbilityAst {
        filter: cards.phrase,
        modifications: vec![ContinuousModificationAst::CardsHave {
            zone: cards.zone,
            of_each_player: cards.of_each_player,
            abilities,
        }],
        condition,
        replacement: None,
    }))
}

pub(crate) fn parse_verb(stream: &mut TokenStream) -> Option<VerbAst> {
    let start = stream.checkpoint();
    let parsed = verb(stream);
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed
}

fn verb(stream: &mut TokenStream) -> Option<VerbAst> {
    let cards = cards(stream)?;
    if cards.zone != Some(ZoneKind::Graveyard)
        || cards.of_each_player
        || !matches!(
            cards.phrase.determiner,
            Some(DeterminerAst::Each | DeterminerAst::Target)
        )
    {
        return None;
    }
    Some(VerbAst::GrantToCards {
        abilities: granted(stream, &["gains", "gain"], true)?,
        cards: cards.phrase,
    })
}

fn cards(stream: &mut TokenStream) -> Option<CardsAst> {
    let start = stream.checkpoint();
    let mut other_than = Vec::new();
    let determiner = stream.match_word("each").then_some(DeterminerAst::Each);
    if determiner.is_some()
        && stream
            .peek_word()
            .is_some_and(|word| word.starts_with("non"))
    {
        other_than.extend(try_parse_adjective(stream));
    }
    let phrase = if let Some(either) = one_kind_and_another(stream) {
        NounPhraseAst {
            determiner,
            adjectives: other_than.into_iter().chain([either]).collect(),
            head: crate::ast::HeadNounAst::Card,
            qualifiers: Vec::new(),
        }
    } else {
        stream.restore(start);
        parse_noun_phrase(stream).ok()?
    };
    let (zone, of_each_player) = if match_words(stream, &["in", "your", "hand"]) {
        (Some(ZoneKind::Hand), false)
    } else if match_words(stream, &["in", "your", "graveyard"]) {
        (Some(ZoneKind::Graveyard), false)
    } else if match_words(stream, &["in", "each", "player's", "hand"]) {
        (Some(ZoneKind::Hand), true)
    } else if off_battlefield(stream) {
        (None, false)
    } else {
        return None;
    };
    Some(CardsAst {
        phrase,
        zone,
        of_each_player,
    })
}

fn one_kind_and_another(stream: &mut TokenStream) -> Option<AdjectiveAst> {
    let one = try_parse_adjective(stream)?;
    let other = stream
        .match_word("and")
        .then(|| try_parse_adjective(stream))??;
    (stream.match_word("card") || stream.match_word("cards"))
        .then(|| AdjectiveAst::Or(vec![one, other]))
}

fn off_battlefield(stream: &mut TokenStream) -> bool {
    let _ = stream.match_word("that");
    match_words(stream, &["isn't", "on", "the", "battlefield"])
}

fn granted(
    stream: &mut TokenStream,
    verbs: &[&str],
    until_end_of_turn: bool,
) -> Option<Vec<AbilityAst>> {
    if !verbs.iter().any(|verb| stream.match_word(verb)) {
        return None;
    }
    let lasts = |stream: &mut TokenStream| {
        !until_end_of_turn || match_words(stream, &["until", "end", "of", "turn"])
    };
    let before = stream.checkpoint();
    if let Some(ability) = parse_cycling(stream).or_else(|| parse_activated_keyword(stream)) {
        let ends = lasts(stream);
        let _ = stream.match_exact_token(&Token::Period);
        return ends.then(|| vec![ability]);
    }
    stream.restore(before);
    for kind in [KeywordId::Scavenge, KeywordId::Unearth] {
        if stream.match_word(kind.name())
            && lasts(stream)
            && stream.match_exact_token(&Token::Period)
            && costs_its_mana_cost(stream, kind)
        {
            let _ = stream.match_exact_token(&Token::Period);
            return Some(vec![AbilityAst::ActivatedKeyword {
                kind,
                value: None,
                cost: vec![CostAst::ManaCostOf(Box::new(NounPhraseAst::self_ref()))],
            }]);
        }
        stream.restore(before);
    }
    for kind in [KeywordId::Flashback, KeywordId::Madness, KeywordId::Miracle] {
        if !stream.match_word(kind.name()) {
            continue;
        }
        let priced = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Minus);
        if let Some(Token::Mana(mana)) = stream.peek_token().cloned() {
            stream.next();
            let ends = lasts(stream);
            let _ = stream.match_exact_token(&Token::Period);
            return ends.then(|| vec![AbilityAst::Keyword(keyword(kind, CostAst::Mana(mana)))]);
        }
        stream.restore(priced);
        let own_cost = lasts(stream)
            && stream.match_exact_token(&Token::Period)
            && costs_its_mana_cost(stream, kind);
        let _ = stream.match_exact_token(&Token::Period);
        return own_cost.then(|| vec![AbilityAst::Keyword(keyword_for_its_mana_cost(kind))]);
    }
    let abilities = spell_gains(stream)?;
    let ends = lasts(stream);
    let _ = stream.match_exact_token(&Token::Period);
    ends.then(|| abilities.into_iter().map(AbilityAst::Keyword).collect())
}

fn costs_its_mana_cost(stream: &mut TokenStream, kind: KeywordId) -> bool {
    (stream.match_word("the") || stream.match_word("its"))
        && stream.match_word(kind.name())
        && match_words(stream, &["cost", "is", "equal", "to"])
        && (stream.match_word("its") || match_words(stream, &["that", "card's"]))
        && match_words(stream, &["mana", "cost"])
}

fn keyword_for_its_mana_cost(kind: KeywordId) -> KeywordAbilityAst {
    keyword(
        kind,
        CostAst::ManaCostOf(Box::new(NounPhraseAst::self_ref())),
    )
}

pub(crate) fn parse_replicate_for_mana_cost(stream: &mut TokenStream) -> Option<KeywordAbilityAst> {
    let start = stream.checkpoint();
    let kind = KeywordId::Replicate;
    if stream.match_word(kind.name())
        && stream.match_exact_token(&Token::Period)
        && costs_its_mana_cost(stream, kind)
    {
        return Some(keyword_for_its_mana_cost(kind));
    }
    stream.restore(start);
    None
}

fn keyword(kind: KeywordId, cost: CostAst) -> KeywordAbilityAst {
    KeywordAbilityAst {
        kind,
        quality: None,
        value: None,
        cost: vec![cost],
    }
}

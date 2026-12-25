use crate::ast::{
    AbilityAst, AdjectiveAst, ConditionAst, ContinuousModificationAst, CostAst, DeterminerAst,
    HeadNounAst, KeywordAbilityAst, NounPhraseAst, QualifierAst, StaticAbilityAst, ValueAst,
    VerbAst,
};
use crate::grammar::activated_keywords::parse_activated_keyword;
use crate::grammar::cycling::parse_cycling;
use crate::grammar::keyword_ability::{keyword_names, spell_gains};
use crate::grammar::keyword_cost::parse_keyword_cost;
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
    let parsed = castable_with_keyword(stream).or_else(|| {
        stream.restore(start);
        static_grant(stream)
    });
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed
}

fn castable_with_keyword(stream: &mut TokenStream) -> Option<AbilityAst> {
    if !match_words(stream, &["you", "may", "cast"]) {
        return None;
    }
    let mut spells = parse_noun_phrase(stream).ok()?;
    if spells.head != HeadNounAst::Spell
        || spells.determiner.is_some()
        || !match_words(stream, &["from", "your", "graveyard", "using", "their"])
    {
        return None;
    }
    let keyword = [KeywordId::Sneak, KeywordId::Warp, KeywordId::Blitz]
        .into_iter()
        .find(|keyword| stream.match_word(keyword.name()))?;
    if !stream.match_word("abilities") {
        return None;
    }
    let _ = stream.match_exact_token(&Token::Period);
    if stream.has_more() {
        return None;
    }
    spells.head = HeadNounAst::Card;
    spells.determiner = Some(DeterminerAst::Each);
    let permission = AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst::self_ref(),
        modifications: vec![ContinuousModificationAst::CastableFromGraveyardFor(keyword)],
        condition: None,
        replacement: None,
    });
    Some(AbilityAst::Static(StaticAbilityAst {
        filter: spells,
        modifications: vec![ContinuousModificationAst::CardsHave {
            zone: Some(ZoneKind::Graveyard),
            of_each_player: false,
            abilities: vec![permission],
        }],
        condition: None,
        replacement: None,
    }))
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
    let mut phrase = if let Some(either) = one_kind_and_another(stream) {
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
    if stream.match_word("without") {
        let kinds = keyword_names(stream)?;
        phrase.qualifiers.push(QualifierAst::WithoutKeyword(kinds));
    }
    Some(CardsAst {
        phrase,
        zone,
        of_each_player,
    })
}

fn one_kind_and_another(stream: &mut TokenStream) -> Option<AdjectiveAst> {
    let either = one_type_and_another(stream)?;
    (stream.match_word("card") || stream.match_word("cards")).then_some(either)
}

fn one_type_and_another(stream: &mut TokenStream) -> Option<AdjectiveAst> {
    let one = try_parse_adjective(stream)?;
    let other = stream
        .match_word("and")
        .then(|| try_parse_adjective(stream))??;
    Some(AdjectiveAst::Or(vec![one, other]))
}

pub(crate) fn spells_you_cast(stream: &mut TokenStream) -> Option<NounPhraseAst> {
    let start = stream.checkpoint();
    if stream.match_word("each")
        && let Some(either) = one_type_and_another(stream)
        && let Ok(mut phrase) = parse_noun_phrase(stream)
        && phrase.head == HeadNounAst::Spell
    {
        phrase.determiner = Some(DeterminerAst::Each);
        phrase.adjectives.push(either);
        return Some(phrase);
    }
    stream.restore(start);
    parse_noun_phrase(stream)
        .ok()
        .filter(|phrase| phrase.head == HeadNounAst::Spell)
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
    if let Some(mut ability) = parse_cycling(stream).or_else(|| parse_activated_keyword(stream)) {
        price_x_at_mana_value(stream, &mut ability);
        let ends = lasts(stream);
        let _ = stream.match_exact_token(&Token::Period);
        return ends.then(|| vec![ability]);
    }
    stream.restore(before);
    for kind in [
        KeywordId::Scavenge,
        KeywordId::Unearth,
        KeywordId::Embalm,
        KeywordId::Encore,
    ] {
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
    if stream.match_word(KeywordId::Foretell.name())
        && stream.match_exact_token(&Token::Period)
        && let Some(foretell) = foretell_for_less(stream)
    {
        let _ = stream.match_exact_token(&Token::Period);
        return Some(vec![AbilityAst::Keyword(foretell)]);
    }
    stream.restore(before);
    if let Some(escape) = escape_for_mana_cost_and_cards(stream, until_end_of_turn) {
        return Some(vec![AbilityAst::Keyword(escape)]);
    }
    stream.restore(before);
    for kind in [
        KeywordId::Flashback,
        KeywordId::Madness,
        KeywordId::Miracle,
        KeywordId::Harmonize,
        KeywordId::Mayhem,
        KeywordId::Warp,
        KeywordId::Sneak,
        KeywordId::BeamMeUp,
    ] {
        if !name_of(stream, kind) {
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

fn price_x_at_mana_value(stream: &mut TokenStream, ability: &mut AbilityAst) {
    let start = stream.checkpoint();
    let AbilityAst::ActivatedKeyword { cost, .. } = ability else {
        return;
    };
    let only_x = matches!(cost.as_slice(), [CostAst::Mana(mana)]
        if mana.x == 1 && mana.mana_value() == 0);
    if only_x
        && stream.match_exact_token(&Token::Comma)
        && stream.match_word("where")
        && stream.match_exact_token(&Token::Variable('X'))
        && match_words(stream, &["is", "its", "mana", "value"])
    {
        *cost = vec![CostAst::GenericMana(ValueAst::Property {
            of: Box::new(NounPhraseAst::self_ref()),
            prop: mtg_ir::obj_ref::ObjProperty::ManaValue,
        })];
        return;
    }
    stream.restore(start);
}

fn escape_for_mana_cost_and_cards(
    stream: &mut TokenStream,
    until_end_of_turn: bool,
) -> Option<KeywordAbilityAst> {
    let kind = KeywordId::Escape;
    let named = stream.match_word(kind.name())
        && (!until_end_of_turn || match_words(stream, &["until", "end", "of", "turn"]))
        && stream.match_exact_token(&Token::Period)
        && costs_its_mana_cost(stream, kind)
        && stream.match_word("plus");
    let cards = named.then(|| parse_keyword_cost(stream)).flatten()?;
    let _ = stream.match_exact_token(&Token::Period);
    let mut escape = keyword_for_its_mana_cost(kind);
    escape.cost.push(cards);
    Some(escape)
}

fn name_of(stream: &mut TokenStream, kind: KeywordId) -> bool {
    match_words(stream, &kind.name().split(' ').collect::<Vec<_>>())
}

fn costs_its_mana_cost(stream: &mut TokenStream, kind: KeywordId) -> bool {
    (stream.match_word("the") || stream.match_word("its"))
        && name_of(stream, kind)
        && match_words(stream, &["cost", "is", "equal", "to"])
        && (stream.match_word("its")
            || match_words(stream, &["that", "card's"])
            || match_words(stream, &["that", "spell's"])
            || match_words(stream, &["the", "card's"]))
        && match_words(stream, &["mana", "cost"])
}

pub(crate) fn foretell_for_less(stream: &mut TokenStream) -> Option<KeywordAbilityAst> {
    let kind = KeywordId::Foretell;
    let reduced = match_words(stream, &["its", kind.name(), "cost", "is"]) && {
        let _ = match_words(stream, &["equal", "to"]);
        match_words(stream, &["its", "mana", "cost", "reduced", "by"])
    };
    let Some(Token::Mana(less)) = stream.peek_token().cloned().filter(|_| reduced) else {
        return None;
    };
    stream.next();
    Some(KeywordAbilityAst {
        value: Some(ValueAst::Fixed(i64::from(less.generic))),
        ..keyword_for_its_mana_cost(kind)
    })
}

fn keyword_for_its_mana_cost(kind: KeywordId) -> KeywordAbilityAst {
    keyword(
        kind,
        CostAst::ManaCostOf(Box::new(NounPhraseAst::self_ref())),
    )
}

pub(crate) fn parse_keyword_for_mana_cost(stream: &mut TokenStream) -> Option<KeywordAbilityAst> {
    let start = stream.checkpoint();
    for kind in [KeywordId::Replicate, KeywordId::Emerge, KeywordId::Blitz] {
        if stream.match_word(kind.name())
            && stream.match_exact_token(&Token::Period)
            && costs_its_mana_cost(stream, kind)
        {
            return Some(keyword_for_its_mana_cost(kind));
        }
        stream.restore(start);
    }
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

use crate::ast::*;
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::KeywordPlace;
use mtg_ir::keyword::KeywordId;

fn match_words(stream: &mut TokenStream, words: &str) -> bool {
    let start = stream.checkpoint();
    let matched = words.split(' ').all(|word| stream.match_word(word));
    if !matched {
        stream.restore(start);
    }
    matched
}

fn keyword_name(stream: &mut TokenStream) -> Option<KeywordId> {
    if stream.match_word(KeywordId::Landwalk.name()) {
        return Some(KeywordId::Landwalk);
    }
    crate::grammar::keyword_ability::keyword_name(stream)
}

fn match_source(stream: &mut TokenStream) -> bool {
    stream.match_exact_token(&Token::SelfRef)
        || stream.match_word("it")
        || match_words(stream, "this creature")
}

fn holder(
    stream: &mut TokenStream,
    keyword: KeywordId,
) -> Option<(Option<CardType>, KeywordPlace)> {
    let has = |stream: &mut TokenStream| {
        stream.match_word("has") && keyword_name(stream) == Some(keyword)
    };
    let with = |stream: &mut TokenStream| {
        stream.match_word("with") && keyword_name(stream) == Some(keyword)
    };
    if match_words(stream, "you control a creature") {
        return with(stream).then_some((Some(CardType::Creature), KeywordPlace::YouControl));
    }
    if !stream.match_word("a") {
        return None;
    }
    let card_type = stream.match_word("creature").then_some(CardType::Creature);
    if card_type.is_some() && match_words(stream, "you control") {
        return has(stream).then_some((card_type, KeywordPlace::YouControl));
    }
    if !stream.match_word("card") {
        return None;
    }
    if match_words(stream, "in your graveyard") {
        return has(stream).then_some((card_type, KeywordPlace::YourGraveyard));
    }
    if match_words(stream, "exiled with") {
        return (match_source(stream) && has(stream))
            .then_some((card_type, KeywordPlace::ExiledWithSource));
    }
    (with(stream) && match_words(stream, "is in a graveyard"))
        .then_some((card_type, KeywordPlace::AnyGraveyard))
}

fn same_is_true_for(stream: &mut TokenStream, first: KeywordId) -> Option<Vec<KeywordId>> {
    let mut kinds = vec![first];
    if !(stream.match_exact_token(&Token::Period) && match_words(stream, "the same is true for")) {
        return None;
    }
    loop {
        kinds.push(keyword_name(stream)?);
        let comma = stream.match_exact_token(&Token::Comma);
        let and = stream.match_word("and");
        if !comma && !and {
            break;
        }
    }
    let _ = stream.match_exact_token(&Token::Period);
    Some(kinds)
}

fn granted(
    kinds: Vec<KeywordId>,
    (card_type, place): (Option<CardType>, KeywordPlace),
) -> Vec<ContinuousModificationAst> {
    vec![ContinuousModificationAst::KeywordsAmong {
        kinds,
        card_type,
        place,
    }]
}

fn granted_first(stream: &mut TokenStream, verbs: [&str; 2]) -> Option<(NounPhraseAst, KeywordId)> {
    let subject = if match_source(stream) {
        NounPhraseAst::self_ref()
    } else {
        parse_noun_phrase(stream).ok()?
    };
    (stream.match_word(verbs[0]) || stream.match_word(verbs[1])).then_some(())?;
    Some((subject, keyword_name(stream)?))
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
    let (filter, first, among) = if match_words(stream, "as long as") {
        let start = stream.checkpoint();
        let keyword = KeywordId::ALL.iter().copied().find(|keyword| {
            stream.restore(start);
            holder(stream, *keyword).is_some()
        })?;
        stream.restore(start);
        let among = holder(stream, keyword)?;
        let _ = stream.match_exact_token(&Token::Comma);
        let (filter, granted) = granted_first(stream, ["has", "have"])?;
        (granted == keyword).then_some((filter, keyword, among))?
    } else {
        let (filter, keyword) = granted_first(stream, ["has", "have"])?;
        match_words(stream, "as long as").then_some(())?;
        (filter, keyword, holder(stream, keyword)?)
    };
    (among.1 != KeywordPlace::YouControl).then_some(())?;
    let kinds = same_is_true_for(stream, first)?;
    Some(AbilityAst::Static(StaticAbilityAst {
        filter,
        modifications: granted(kinds, among),
        condition: None,
        replacement: None,
    }))
}

pub(crate) fn parse_gain(stream: &mut TokenStream) -> Option<VerbAst> {
    let start = stream.checkpoint();
    let parsed = gain(stream);
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed
}

fn gain(stream: &mut TokenStream) -> Option<VerbAst> {
    let (target, first) = granted_first(stream, ["gains", "gain"])?;
    match_words(stream, "until end of turn if").then_some(())?;
    let among = holder(stream, first)?;
    let kinds = same_is_true_for(stream, first)?;
    Some(VerbAst::Restrict {
        target,
        modifications: granted(kinds, among),
        duration: DurationAst::UntilEndOfTurn,
    })
}

use crate::ast::*;
use crate::grammar::keyword_ability::{keyword_name, parse_keyword_abilities};
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;
use mtg_ir::keyword::KeywordId;

pub(crate) struct AsThough {
    pub modifications: Vec<ContinuousModificationAst>,
    pub this_turn: bool,
}

fn match_words(stream: &mut TokenStream, words: &str) -> bool {
    let start = stream.checkpoint();
    let matched = words.split(' ').all(|word| stream.match_word(word));
    if !matched {
        stream.restore(start);
    }
    matched
}

fn allowed_by(stream: &mut TokenStream) -> Option<(&'static [KeywordId], bool)> {
    if stream.match_word("attack") {
        return Some((&[KeywordId::Defender], false));
    }
    if !stream.match_word("be") {
        return None;
    }
    if stream.match_word("blocked") {
        return Some((&[KeywordId::Landwalk], false));
    }
    let _ = stream.match_word("the");
    if !(match_words(stream, "target of spells and abilities")
        || match_words(stream, "targets of spells and abilities"))
    {
        return None;
    }
    Some((
        &[KeywordId::Hexproof, KeywordId::Shroud],
        match_words(stream, "you control"),
    ))
}

fn named(stream: &mut TokenStream) -> Option<Vec<KeywordAbilityAst>> {
    parse_keyword_abilities(stream)
        .or_else(|| keyword_name(stream).map(|kind| vec![KeywordAbilityAst::plain(kind)]))
}

fn landwalk_holders(stream: &mut TokenStream) -> Option<AbilityAst> {
    if !match_words(stream, "creatures with") {
        return None;
    }
    let held = if match_words(stream, "landwalk abilities") || stream.match_word("landwalk") {
        vec![KeywordAbilityAst::plain(KeywordId::Landwalk)]
    } else {
        named(stream)?
    };
    let as_though = parse(stream)?;
    let same = !as_though.this_turn
        && as_though.modifications.len() == held.len()
        && as_though.modifications.iter().zip(&held).all(|(m, held)| {
            matches!(m, ContinuousModificationAst::AsThoughWithout { keyword, .. }
                if keyword == held && held.kind == KeywordId::Landwalk)
        });
    let _ = stream.match_exact_token(&Token::Period);
    same.then_some(AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst {
            determiner: None,
            adjectives: Vec::new(),
            head: HeadNounAst::Creature,
            qualifiers: Vec::new(),
        },
        modifications: as_though.modifications,
        condition: None,
        replacement: None,
    }))
}

pub(crate) fn parse_static(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    let parsed = landwalk_holders(stream);
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed
}

fn may_block(stream: &mut TokenStream) -> Option<AsThough> {
    if !match_words(stream, "can block creatures with") {
        return None;
    }
    let kind = keyword_name(stream)?;
    if !(match_words(stream, "as though it had")
        || match_words(stream, "as though they didn't have")
        || match_words(stream, "as though they had"))
    {
        return None;
    }
    (keyword_name(stream)? == kind).then(|| AsThough {
        modifications: vec![ContinuousModificationAst::MayBlockCreaturesWith(kind)],
        this_turn: false,
    })
}

fn parse(stream: &mut TokenStream) -> Option<AsThough> {
    if !stream.match_word("can") {
        return None;
    }
    let (kinds, for_you) = allowed_by(stream)?;
    let this_turn = match_words(stream, "this turn");
    if !match_words(stream, "as though")
        || !(stream.match_word("it") || stream.match_word("they"))
        || !match_words(stream, "didn't have")
    {
        return None;
    }
    let keywords = if match_words(stream, "those abilities") {
        kinds
            .iter()
            .map(|kind| KeywordAbilityAst::plain(*kind))
            .collect()
    } else {
        named(stream)?
    };
    keywords
        .iter()
        .all(|keyword| kinds.contains(&keyword.kind))
        .then(|| AsThough {
            modifications: keywords
                .into_iter()
                .map(|keyword| ContinuousModificationAst::AsThoughWithout { keyword, for_you })
                .collect(),
            this_turn,
        })
}

pub(crate) fn parse_as_though(stream: &mut TokenStream) -> Option<AsThough> {
    let start = stream.checkpoint();
    let parsed = may_block(stream).or_else(|| {
        stream.restore(start);
        parse(stream)
    });
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed
}

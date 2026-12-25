use crate::ast::{CostAst, ValueAst};
use crate::grammar::cost::parse_costs;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;
use mtg_ir::KeywordId;

pub(crate) fn parse_kicked_with(stream: &mut TokenStream) -> Option<Vec<CostAst>> {
    let start = stream.checkpoint();
    if match_words(stream, &["with", "its"])
        && let Ok(cost) = parse_costs(stream)
        && stream.match_word("kicker")
    {
        return Some(cost);
    }
    stream.restore(start);
    None
}

pub(crate) fn parse_time_kicked(stream: &mut TokenStream) -> Option<ValueAst> {
    if !stream.match_word("time") {
        return None;
    }
    let subject = stream.match_word("it")
        || stream.match_exact_token(&Token::SelfRef)
        || match_words(stream, &["this", "spell"]);
    (subject && match_words(stream, &["was", "kicked"]))
        .then(|| ValueAst::TimesKicked(parse_kicked_with(stream)))
}

pub(crate) fn parse_cost_paid(stream: &mut TokenStream) -> Option<KeywordId> {
    let start = stream.checkpoint();
    if (stream.match_word("it")
        || stream.match_exact_token(&Token::SelfRef)
        || match_words(stream, &["this", "permanent"]))
        && stream.match_word("escaped")
    {
        return Some(KeywordId::Escape);
    }
    stream.restore(start);
    if (stream.match_exact_token(&Token::SelfRef)
        || match_words(stream, &["this", "spell"])
        || stream.match_word("it"))
        && stream.match_word("was")
    {
        for (word, keyword) in [
            ("foretold", KeywordId::Foretell),
            ("bargained", KeywordId::Bargain),
        ] {
            if stream.match_word(word) {
                return Some(keyword);
            }
        }
    }
    stream.restore(start);
    if (stream.match_exact_token(&Token::SelfRef)
        || match_words(stream, &["this", "spell"])
        || stream.match_word("it"))
        && stream.match_word("was")
        || match_words(stream, &["they", "were"])
    {
        for kind in [KeywordId::WebSlinging, KeywordId::Teamwork] {
            if match_words(stream, &["cast", "using", kind.name()]) {
                return Some(kind);
            }
        }
    }
    stream.restore(start);
    if ["its", "his", "her", "their"]
        .iter()
        .any(|word| stream.match_word(word))
        || stream.match_exact_token(&Token::SelfRef) && stream.match_word("'s")
    {
        for kind in [
            KeywordId::Madness,
            KeywordId::Buyback,
            KeywordId::Flashback,
            KeywordId::Evoke,
            KeywordId::Prowl,
            KeywordId::Overload,
            KeywordId::Dash,
            KeywordId::Blitz,
            KeywordId::Casualty,
            KeywordId::Cleave,
            KeywordId::Disturb,
            KeywordId::Squad,
            KeywordId::Offspring,
            KeywordId::Awaken,
            KeywordId::Surge,
            KeywordId::Emerge,
            KeywordId::Spectacle,
            KeywordId::Miracle,
            KeywordId::Freerunning,
            KeywordId::Impending,
            KeywordId::Harmonize,
            KeywordId::Warp,
            KeywordId::Mayhem,
            KeywordId::WebSlinging,
            KeywordId::Sneak,
            KeywordId::Gift,
        ] {
            if match_words(stream, &[kind.name(), "cost", "was", "paid"]) {
                return Some(kind);
            }
        }
    }
    stream.restore(start);
    None
}

use crate::ast::*;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;

pub(crate) fn parse_vote_verb(stream: &mut TokenStream) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if match_words(stream, &["starting", "with", "you"])
        && (stream.match_exact_token(&Token::Comma) || stream.peek_word() == Some("each"))
        && match_words(stream, &["each", "player", "votes", "for"])
        && let Some(options) = parse_vote_options(stream)
    {
        return Some(VerbAst::Vote { options });
    }
    stream.restore(cp);
    None
}

fn parse_vote_options(stream: &mut TokenStream) -> Option<Vec<String>> {
    let mut options = Vec::new();
    loop {
        options.push(stream.peek_word()?.to_string());
        stream.next();
        let comma = stream.match_exact_token(&Token::Comma);
        if stream.match_word("or") {
            options.push(stream.peek_word()?.to_string());
            stream.next();
            return Some(options);
        }
        if !comma {
            return None;
        }
    }
}

pub(crate) fn parse_vote_count(stream: &mut TokenStream) -> Option<String> {
    let cp = stream.checkpoint();
    if let Some(choice) = stream.peek_word().map(str::to_string) {
        stream.next();
        if stream.match_word("vote") {
            return Some(choice);
        }
    }
    stream.restore(cp);
    None
}

pub(crate) fn parse_additional_votes(stream: &mut TokenStream) -> Option<AbilityAst> {
    let cp = stream.checkpoint();
    if match_words(stream, &["while", "voting"]) && stream.match_exact_token(&Token::Comma) {
        let optional = match_words(stream, &["you", "may", "vote"]);
        let count = (optional || match_words(stream, &["you", "get"]))
            .then(|| parse_vote_bonus(stream, if optional { "time" } else { "vote" }))
            .flatten();
        if let Some(count) = count {
            let _ = stream.match_exact_token(&Token::Period);
            return Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: vec![ContinuousModificationAst::ExtraVotes { count, optional }],
                condition: None,
                replacement: None,
            }));
        }
    }
    stream.restore(cp);
    None
}

fn parse_vote_bonus(stream: &mut TokenStream, noun: &str) -> Option<u32> {
    if match_words(stream, &["an", "additional", noun]) {
        return Some(1);
    }
    let Some(Token::Number(count)) = stream.peek_token().cloned() else {
        return None;
    };
    stream.next();
    let nouns = format!("{noun}s");
    match_words(stream, &["additional", &nouns]).then(|| u32::try_from(count).ok())?
}

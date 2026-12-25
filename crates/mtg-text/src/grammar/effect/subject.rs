use crate::ast::*;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

pub fn try_parse_subject(stream: &mut TokenStream) -> (SubjectAst, bool) {
    if stream.match_word("you") {
        return (SubjectAst::You, true);
    }
    let cp_its = stream.checkpoint();
    if stream.match_word("its") && stream.match_word("controller") {
        return (SubjectAst::ItsController, true);
    }
    stream.restore(cp_its);

    let cp_tp = stream.checkpoint();
    if stream.match_word("that") && stream.match_word("player") {
        return (SubjectAst::ThatPlayer, true);
    }
    stream.restore(cp_tp);

    if stream.match_word("enchanted")
        && (stream.match_word("player") || stream.match_word("opponent"))
    {
        return (SubjectAst::EnchantedPlayer, true);
    }
    stream.restore(cp_tp);

    let cp_dp = stream.checkpoint();
    let _ = stream.match_word("the");
    if stream.match_word("defending") && stream.match_word("player") {
        return (SubjectAst::DefendingPlayer, true);
    }
    stream.restore(cp_dp);

    let cp_that = stream.checkpoint();
    if stream.match_word("that")
        && (stream.match_word("creature's")
            || stream.match_word("permanent's")
            || stream.match_word("spell's"))
        && stream.match_word("controller")
    {
        return (SubjectAst::ItsController, true);
    }
    stream.restore(cp_that);
    if stream.match_exact_token(&Token::SelfRef) {
        return (SubjectAst::SelfToken, true);
    }
    if stream.match_exact_token(&Token::GranterRef) {
        return (SubjectAst::GranterToken, true);
    }
    let cp_target = stream.checkpoint();
    if stream.match_word("target") {
        if stream.match_word("player") {
            return (
                SubjectAst::TargetPlayer(Box::new(NounPhraseAst {
                    determiner: Some(DeterminerAst::Target),
                    adjectives: Vec::new(),
                    head: HeadNounAst::Player,
                    qualifiers: Vec::new(),
                })),
                true,
            );
        }
        if stream.match_word("opponent") {
            return (SubjectAst::TargetOpponent, true);
        }
        stream.restore(cp_target);
    }
    let cp_each = stream.checkpoint();
    if stream.match_word("each") {
        if stream.match_word("player") {
            return (SubjectAst::EachPlayer, true);
        }
        if stream.match_word("opponent") {
            return (SubjectAst::EachOpponent, true);
        }
        stream.restore(cp_each);
    }

    (SubjectAst::You, false)
}

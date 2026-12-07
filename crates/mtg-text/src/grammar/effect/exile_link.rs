//! Parser for face-down exile and for the ability linked to what an object exiled (rules
//! 406.3 and 406.6).

use crate::ast::*;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;
use mtg_ir::zone::ZoneKind;

/// "face down" after the object of "exile".
pub(crate) fn match_face_down(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    if stream.match_word("face") && stream.match_word("down") {
        return true;
    }
    stream.restore(cp);
    false
}

/// "may cast that card for as long as it remains exiled", after the subject "you".
pub(crate) fn parse_may_cast_exiled(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    let head = [
        "may", "cast", "that", "card", "for", "as", "long", "as", "it",
    ];
    if head.iter().all(|w| stream.match_word(w))
        && (stream.match_word("remains") || stream.match_word("stays"))
        && stream.match_word("exiled")
    {
        return true;
    }
    stream.restore(cp);
    false
}

/// "each card exiled with this <noun> to its owner's hand" after "return".
pub(crate) fn parse_return_exiled_with(stream: &mut TokenStream) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    let parsed = (|| {
        if !(stream.match_word("each")
            && stream.match_word("card")
            && stream.match_word("exiled")
            && stream.match_word("with"))
        {
            return None;
        }
        // The source: "this creature" is written as the self reference.
        if !stream.match_exact_token(&Token::SelfRef) {
            if !stream.match_word("this") {
                return None;
            }
            stream.next()?;
        }
        if !stream.match_word("to") {
            return None;
        }
        if stream.match_word("its") && stream.match_word("owner's") && stream.match_word("hand") {
            Some(ZoneKind::Hand)
        } else {
            None
        }
    })();
    match parsed {
        Some(to) => Some(VerbAst::ReturnExiledWith { to }),
        None => {
            stream.restore(cp);
            None
        }
    }
}

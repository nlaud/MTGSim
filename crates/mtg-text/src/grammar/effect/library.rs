//! Parser for the verbs that move cards into or out of a whole zone (rules 400.12 and 401.7).

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::stream::TokenStream;
use mtg_ir::effect::LibraryPosition;

/// "their hand" or "your hand" after "discard".
pub(crate) fn parse_discard_hand(stream: &mut TokenStream, subject: SubjectAst) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if (stream.match_word("their") || stream.match_word("your")) && stream.match_word("hand") {
        return Some(VerbAst::DiscardHand { player: subject });
    }
    stream.restore(cp);
    None
}

/// The tail of "put target card from your graveyard <position> your library".
pub(crate) fn parse_put_in_library(stream: &mut TokenStream) -> Result<VerbAst, ParseError> {
    let target = parse_noun_phrase(stream)?;
    if !(stream.match_word("from") && stream.match_word("your") && stream.match_word("graveyard")) {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    let position = if stream.match_word("on") {
        if stream.match_word("top") {
            if !(stream.match_word("of")
                && stream.match_word("your")
                && stream.match_word("library"))
            {
                return Err(ParseError::Unparsed(stream.remaining_span()));
            }
            LibraryPosition::FromTop(1)
        } else if stream.match_word("the")
            && stream.match_word("bottom")
            && stream.match_word("of")
            && stream.match_word("your")
            && stream.match_word("library")
        {
            LibraryPosition::Bottom
        } else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
    } else if stream.match_word("into") {
        if !(stream.match_word("your") && stream.match_word("library")) {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        let n = [
            ("second", 2),
            ("third", 3),
            ("fourth", 4),
            ("fifth", 5),
            ("sixth", 6),
        ]
        .iter()
        .find(|(w, _)| stream.match_word(w))
        .map(|(_, n)| *n);
        let Some(n) = n else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        };
        if !(stream.match_word("from") && stream.match_word("the") && stream.match_word("top")) {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        LibraryPosition::FromTop(n)
    } else {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    };
    Ok(VerbAst::PutInLibrary { target, position })
}

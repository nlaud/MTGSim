//! Parser for creatures that enter combat attacking or blocking, and for reselecting an attack
//! (rules 506.3, 508.4 and 508.7).

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::stream::TokenStream;

/// "tapped and attacking", "attacking", each with an optional named defender: "attacking
/// defending player" or "attacking that player".
fn parse_attacking(stream: &mut TokenStream) -> Option<CombatEntryAst> {
    let cp = stream.checkpoint();
    let tapped = stream.match_word("tapped") && stream.match_word("and");
    if !tapped {
        stream.restore(cp);
    }
    if !stream.match_word("attacking") {
        stream.restore(cp);
        return None;
    }
    let cp_defender = stream.checkpoint();
    let defender = if stream.match_word("defending") && stream.match_word("player") {
        Some(SubjectAst::DefendingPlayer)
    } else if stream.match_word("that") && stream.match_word("player") {
        Some(SubjectAst::ThatPlayer)
    } else {
        stream.restore(cp_defender);
        None
    };
    Some(CombatEntryAst::Attacking { tapped, defender })
}

/// The words that follow a token or a card put onto the battlefield: "tapped and attacking",
/// "attacking", or "blocking <noun phrase>". A leading "that's" or "that are" is optional.
pub fn parse_combat_entry(stream: &mut TokenStream) -> Option<CombatEntryAst> {
    let cp = stream.checkpoint();
    let _ = stream.match_word("that's")
        || (stream.match_word("that") && (stream.match_word("are") || stream.match_word("is")));
    if let Some(entry) = parse_attacking(stream) {
        return Some(entry);
    }
    if stream.match_word("blocking")
        && let Ok(np) = parse_noun_phrase(stream)
    {
        return Some(CombatEntryAst::Blocking(np));
    }
    stream.restore(cp);
    None
}

/// "<noun phrase> becomes an attacking creature" and "<noun phrase> becomes tapped and
/// attacking": the noun phrase has been parsed already.
pub fn parse_becomes_attacking(stream: &mut TokenStream) -> Option<CombatEntryAst> {
    let cp = stream.checkpoint();
    if !(stream.match_word("becomes") || stream.match_word("become")) {
        return None;
    }
    let _ = stream.match_word("an");
    if let Some(mut entry) = parse_attacking(stream) {
        let _ = stream.match_word("creature");
        // "becomes an attacking creature defending player"
        if let CombatEntryAst::Attacking { defender, .. } = &mut entry
            && defender.is_none()
        {
            let cp_defender = stream.checkpoint();
            if stream.match_word("defending") && stream.match_word("player") {
                *defender = Some(SubjectAst::DefendingPlayer);
            } else {
                stream.restore(cp_defender);
            }
        }
        return Some(entry);
    }
    stream.restore(cp);
    None
}

/// "reselect which player or permanent <noun phrase> is attacking".
pub fn parse_reselect(stream: &mut TokenStream) -> Result<Option<VerbAst>, ParseError> {
    if !stream.match_word("reselect") {
        return Ok(None);
    }
    if !(stream.match_word("which")
        && stream.match_word("player")
        && stream.match_word("or")
        && stream.match_word("permanent"))
    {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    let target = parse_noun_phrase(stream)?;
    if !(stream.match_word("is") && stream.match_word("attacking")) {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    Ok(Some(VerbAst::ReselectAttack { target }))
}

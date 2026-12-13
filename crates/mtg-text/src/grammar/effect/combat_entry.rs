use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::stream::TokenStream;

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

pub fn parse_becomes_attacking(stream: &mut TokenStream) -> Option<CombatEntryAst> {
    let cp = stream.checkpoint();
    if !(stream.match_word("becomes") || stream.match_word("become")) {
        return None;
    }
    let _ = stream.match_word("an");
    if let Some(mut entry) = parse_attacking(stream) {
        let _ = stream.match_word("creature");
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

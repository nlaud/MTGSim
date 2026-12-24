use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value};
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::grammar::vote::parse_vote_verb;
use crate::registry::lookup_creature_subtype;

fn singular_subtype(word: &str) -> String {
    if let Some(st) = lookup_creature_subtype(word) {
        return st;
    }
    if let Some(stem) = word.strip_suffix("es")
        && let Some(st) = lookup_creature_subtype(stem)
    {
        return st;
    }
    if let Some(stem) = word.strip_suffix('s')
        && let Some(st) = lookup_creature_subtype(stem)
    {
        return st;
    }
    let trimmed = word.strip_suffix('s').unwrap_or(word);
    let mut chars = trimmed.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub(crate) fn is_followed_by_then(verb: &VerbAst) -> bool {
    matches!(
        verb,
        VerbAst::Amass { .. }
            | VerbAst::Bolster { .. }
            | VerbAst::Explore { .. }
            | VerbAst::Learn
            | VerbAst::ClaimPrize
            | VerbAst::Mill { .. }
            | VerbAst::Populate
            | VerbAst::Proliferate
            | VerbAst::Support { .. }
            | VerbAst::Connive { .. }
            | VerbAst::Incubate { .. }
            | VerbAst::Recruit { .. }
            | VerbAst::TimeTravel { .. }
            | VerbAst::RingTempts { .. }
            | VerbAst::OpenAttraction
            | VerbAst::Earthbend { .. }
            | VerbAst::Manifest { .. }
            | VerbAst::HealDamage { .. }
    )
}

pub(crate) fn parse_keyword_action_verb(
    stream: &mut TokenStream,
) -> Result<Option<VerbAst>, ParseError> {
    let cp_clash = stream.checkpoint();
    if match_words(stream, &["clash", "with"]) {
        if match_words(stream, &["an", "opponent"]) {
            return Ok(Some(VerbAst::Clash {
                with: SubjectAst::EachOpponent,
            }));
        }
        if match_words(stream, &["defending", "player"]) {
            return Ok(Some(VerbAst::Clash {
                with: SubjectAst::DefendingPlayer,
            }));
        }
        stream.restore(cp_clash);
    }
    if stream.match_word("learn") {
        return Ok(Some(VerbAst::Learn));
    }
    if match_words(stream, &["claim", "the", "prize"]) {
        return Ok(Some(VerbAst::ClaimPrize));
    }
    if let Some(vote) = parse_vote_verb(stream) {
        return Ok(Some(vote));
    }
    if stream.match_word("detain") {
        let target = parse_noun_phrase(stream)?;
        return Ok(Some(VerbAst::Detain { target }));
    }
    if stream.match_word("monstrosity") {
        let count = parse_value(stream)?;
        return Ok(Some(VerbAst::Monstrosity { count }));
    }
    if stream.match_word("proliferate") {
        return Ok(Some(VerbAst::Proliferate));
    }
    if stream.match_word("populate") {
        return Ok(Some(VerbAst::Populate));
    }
    if stream.match_word("bolster") {
        let count = parse_value(stream)?;
        return Ok(Some(VerbAst::Bolster { count }));
    }
    if stream.match_word("support") {
        let ValueAst::Fixed(count) = parse_value(stream)? else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        };
        return Ok(Some(VerbAst::Support {
            count: count as u32,
        }));
    }
    if stream.match_word("adapt") {
        let count = parse_value(stream)?;
        return Ok(Some(VerbAst::Adapt { count }));
    }
    if stream.match_word("amass") {
        let cp = stream.checkpoint();
        if let Some(word) = stream.peek_word().map(str::to_string) {
            stream.next();
            if let Ok(count) = parse_value(stream) {
                return Ok(Some(VerbAst::Amass {
                    subtype: singular_subtype(&word),
                    count,
                }));
            }
        }
        stream.restore(cp);
        let count = parse_value(stream)?;
        return Ok(Some(VerbAst::Amass {
            subtype: "Zombie".to_string(),
            count,
        }));
    }
    Ok(None)
}

pub(crate) fn parse_explore_clause(stream: &mut TokenStream) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if let Ok(target) = parse_noun_phrase(stream)
        && (stream.match_word("explores") || stream.match_word("explore"))
    {
        return Some(VerbAst::Explore { target });
    }
    stream.restore(cp);
    None
}

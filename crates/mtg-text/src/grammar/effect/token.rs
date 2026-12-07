//! Parser for the create-token verb family.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::effect::clause::capitalize;
use crate::grammar::effect::grant::{
    parse_copy_exceptions, parse_grants, predefined_token_ability,
};
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value};
use crate::grammar::stream::TokenStream;
use crate::registry::*;
use crate::tokenize::Token;
use mtg_ir::card_type::CardType;

pub(crate) fn parse_create_token(
    stream: &mut TokenStream,
    default_player: SubjectAst,
) -> Result<VerbAst, ParseError> {
    // Examples:
    // "a 3/3 green Beast creature token"
    // "two 1/1 white Soldier creature tokens with vigilance"
    // "a token that's a copy of target creature, except it has haste"
    // "a Treasure token"
    let count = parse_value(stream)?;
    // "a tapped and attacking 1/1 ... token"
    let leading_combat = crate::grammar::effect::combat_entry::parse_combat_entry(stream);

    let cp_token_copy = stream.checkpoint();
    let is_tokens = stream.match_word("token") || stream.match_word("tokens");
    let is_that = if stream.match_word("that's") {
        true
    } else if stream.match_word("that") {
        stream.match_word("is") || stream.match_word("are")
    } else {
        false
    };
    let _ = stream.match_word("a");
    let is_copy = stream.match_word("copy") || stream.match_word("copies");
    let is_of = stream.match_word("of");

    if is_tokens && is_that && is_copy && is_of {
        let target = parse_noun_phrase(stream)?;
        let exceptions = parse_copy_exceptions(stream)?;
        let cp_att = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Comma);
        let attach_to = if stream.match_word("attached") && stream.match_word("to") {
            Some(parse_noun_phrase(stream)?)
        } else {
            stream.restore(cp_att);
            None
        };
        return Ok(VerbAst::CreateTokenCopy {
            target,
            count,
            exceptions,
            player: default_player,
            attach_to,
        });
    }
    stream.restore(cp_token_copy);

    // A predefined token: "a Treasure token"
    if let Some(word) = stream.peek_word().map(str::to_lowercase) {
        let cp = stream.checkpoint();
        stream.next();
        if matches!(stream.peek_word(), Some("token" | "tokens")) {
            if let Some(rules_text) = predefined_token_ability(&word) {
                stream.next();
                let ability = crate::grammar::sentence::parse_embedded_ability(rules_text)?;
                let subtype = lookup_subtype(&word).unwrap_or_else(|| capitalize(&word));
                return Ok(VerbAst::CreateToken {
                    count,
                    power: 0,
                    toughness: 0,
                    colors: Vec::new(),
                    subtypes: vec![subtype],
                    card_types: vec![CardType::Artifact],
                    keywords: Vec::new(),
                    abilities: vec![ability],
                    name: None,
                    player: default_player,
                    combat: crate::grammar::effect::combat_entry::parse_combat_entry(stream),
                });
            }
            if matches!(
                word.as_str(),
                "blood" | "powerstone" | "gold" | "junk" | "map"
            ) {
                return Err(ParseError::Unparsed(format!("{word} token not supported")));
            }
        }
        stream.restore(cp);
    }

    // A creature token is written with its power and toughness: 3/3, 1/1. A token without them
    // is a named token this parser does not know.
    let (power, toughness) = if let Some(Token::Pt(p, t)) = stream.peek_token() {
        let p_val = *p;
        let t_val = *t;
        stream.next();
        (p_val, t_val)
    } else {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    };

    // Colors, card types and subtypes, in any order, joined by "and" or commas
    let mut colors = Vec::new();
    let mut subtypes = Vec::new();
    let mut card_types = Vec::new();
    let mut keywords = Vec::new();
    let mut abilities = Vec::new();

    loop {
        if stream.match_word("token") || stream.match_word("tokens") {
            break;
        }
        if stream.match_word("and") || stream.match_exact_token(&Token::Comma) {
            continue;
        }
        let Some(word) = stream.peek_word() else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        };
        let w_lower = word.to_lowercase();
        if let Some(c) = parse_color(&w_lower) {
            if !colors.contains(&c) {
                colors.push(c);
            }
        } else if w_lower == "colorless" {
            // No colors.
        } else if let Some(ct) = parse_card_type(&w_lower) {
            if !card_types.contains(&ct) {
                card_types.push(ct);
            }
        } else if let Some(st) = lookup_subtype(&w_lower) {
            // Between the colors and the word "token" a word can only be a subtype.
            subtypes.push(st);
        } else if stream
            .peek_source()
            .is_some_and(|w| w.starts_with(|c: char| c.is_uppercase()))
            && w_lower.chars().all(|c| c.is_alphabetic() || c == '-')
        {
            // A subtype that no loaded card has yet is written with a capital.
            subtypes.push(capitalize(&w_lower));
        } else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        stream.next();
    }

    if card_types.is_empty() {
        card_types.push(CardType::Creature);
    }

    // Optional "with <keywords, quoted abilities>" joined by "and" and commas
    if stream.match_word("with") {
        for grant in parse_grants(stream)? {
            match grant {
                ContinuousModificationAst::AddKeyword(kw) => keywords.push(kw),
                ContinuousModificationAst::AddAbility(ab) => abilities.push(*ab),
                _ => return Err(ParseError::Unparsed(stream.remaining_span())),
            }
        }
    }

    // Optional "under its controller's control" or "under your control"
    let mut player = default_player;
    if stream.match_word("under") {
        if stream.match_word("its")
            && (stream.match_word("controller's") || stream.match_word("controllers"))
            && stream.match_word("control")
        {
            player = SubjectAst::ItsController;
        } else if stream.match_word("your") && stream.match_word("control") {
            player = SubjectAst::You;
        } else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
    }

    // "... token that's tapped and attacking"
    let combat = match leading_combat {
        Some(entry) => Some(entry),
        None => crate::grammar::effect::combat_entry::parse_combat_entry(stream),
    };

    Ok(VerbAst::CreateToken {
        count,
        power,
        toughness,
        colors,
        subtypes,
        card_types,
        keywords,
        abilities,
        name: None,
        player,
        combat,
    })
}

//! Parser for the create-token verb family.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::effect::clause::capitalize;
use crate::grammar::effect::grant::{
    parse_copy_exceptions, parse_grants, predefined_token_abilities,
};
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value};
use crate::grammar::stream::TokenStream;
use crate::registry::*;
use crate::tokenize::Token;
use mtg_ir::Color;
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
    // A named legendary token: "Name, a legendary 2/2 white Human creature token" (rule 111.9).
    let mut token_name = None;
    let cp_named = stream.checkpoint();
    let mut name_words = Vec::new();
    while stream
        .peek_source()
        .is_some_and(|w| w.starts_with(|c: char| c.is_uppercase()))
    {
        name_words.push(stream.peek_source().unwrap_or_default().to_string());
        stream.next();
    }
    // A token known only by its name: "Create Name." (rule 111.11)
    if !name_words.is_empty() && matches!(stream.peek_token(), None | Some(Token::Period)) {
        return Ok(VerbAst::CreateNamedToken {
            name: name_words.join(" "),
            player: default_player,
        });
    }
    if !name_words.is_empty()
        && stream.match_exact_token(&Token::Comma)
        && (stream.match_word("a") || stream.match_word("an"))
    {
        token_name = Some(name_words.join(" "));
    } else {
        stream.restore(cp_named);
    }
    let count = if token_name.is_some() {
        ValueAst::Fixed(1)
    } else {
        parse_value(stream)?
    };
    let mut supertypes = Vec::new();
    if token_name.is_some() && stream.match_word("legendary") {
        supertypes.push(mtg_ir::card_type::SuperType::Legendary);
    }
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

    // A Role token: "a Monster Role token attached to target creature you control" (rule 111.10j
    // and the rules after it).
    let cp_role = stream.checkpoint();
    let role_name = if stream.match_word("young") {
        stream.match_word("hero").then(|| "Young Hero".to_string())
    } else {
        stream.peek_word().map(capitalize).filter(|w| {
            matches!(
                w.as_str(),
                "Cursed" | "Monster" | "Royal" | "Sorcerer" | "Virtuous" | "Wicked"
            )
        })
    };
    if let Some(role_name) = role_name {
        if role_name != "Young Hero" {
            stream.next();
        }
        if stream.match_word("role") && stream.match_word("token") {
            let attach_to = if stream.match_word("attached") && stream.match_word("to") {
                Some(parse_noun_phrase(stream)?)
            } else {
                None
            };
            let rules_texts = role_token_abilities(&role_name);
            let abilities = rules_texts
                .iter()
                .map(|text| crate::grammar::sentence::parse_embedded_ability(text))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(VerbAst::CreateToken {
                supertypes: Vec::new(),
                attach_to,
                count,
                power: 0,
                toughness: 0,
                colors: Vec::new(),
                subtypes: vec!["Aura".to_string(), "Role".to_string()],
                card_types: vec![CardType::Enchantment],
                keywords: Vec::new(),
                abilities,
                name: Some(role_name),
                player: default_player,
                combat: None,
            });
        }
    }
    stream.restore(cp_role);

    // A predefined token: "a Treasure token"
    if let Some(word) = stream.peek_word().map(str::to_lowercase) {
        let cp = stream.checkpoint();
        stream.next();
        if matches!(stream.peek_word(), Some("token" | "tokens")) {
            // A Walker token is a 2/2 black Zombie creature named Walker (rule 111.10d).
            if word == "walker" {
                stream.next();
                return Ok(VerbAst::CreateToken {
                    supertypes: Vec::new(),
                    attach_to: None,
                    count,
                    power: 2,
                    toughness: 2,
                    colors: vec![Color::Black],
                    subtypes: vec!["Zombie".to_string()],
                    card_types: vec![CardType::Creature],
                    keywords: Vec::new(),
                    abilities: Vec::new(),
                    name: Some("Walker".to_string()),
                    player: default_player,
                    combat: None,
                });
            }
            if let Some(rules_texts) = predefined_token_abilities(&word) {
                stream.next();
                let abilities = rules_texts
                    .iter()
                    .map(|text| crate::grammar::sentence::parse_embedded_ability(text))
                    .collect::<Result<Vec<_>, _>>()?;
                let subtype = lookup_subtype(&word).unwrap_or_else(|| capitalize(&word));
                // A Heartwood token is red and green (rule 111.10x).
                let colors = if word == "heartwood" {
                    vec![Color::Red, Color::Green]
                } else {
                    Vec::new()
                };
                return Ok(VerbAst::CreateToken {
                    supertypes: Vec::new(),
                    attach_to: None,
                    count,
                    power: 0,
                    toughness: 0,
                    colors,
                    subtypes: vec![subtype],
                    card_types: vec![CardType::Artifact],
                    // A Vibranium token is indestructible (rule 111.10w).
                    keywords: if word == "vibranium" {
                        vec![mtg_ir::KeywordId::Indestructible]
                    } else {
                        Vec::new()
                    },
                    abilities,
                    name: None,
                    player: default_player,
                    combat: crate::grammar::effect::combat_entry::parse_combat_entry(stream),
                });
            }
            if matches!(word.as_str(), "junk" | "map") {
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
        supertypes,
        attach_to: None,
        count,
        power,
        toughness,
        colors,
        subtypes,
        card_types,
        keywords,
        abilities,
        name: token_name,
        player,
        combat,
    })
}

/// The abilities of a Role token (rules 111.10j to 111.10r): every Role is an Aura that enchants a
/// creature.
fn role_token_abilities(name: &str) -> Vec<&'static str> {
    let effect = match name {
        "Cursed" => "Enchanted creature has base power 1 and base toughness 1.",
        "Monster" => "Enchanted creature has trample and gets +1/+1.",
        "Royal" => "Enchanted creature has ward {1} and gets +1/+1.",
        "Sorcerer" => "Enchanted creature gets +1/+1 and has \"Whenever ~ attacks, scry 1.\"",
        "Virtuous" => "Enchanted creature gets +1/+1 for each enchantment that you control.",
        "Wicked" => "Enchanted creature gets +1/+1.",
        _ => {
            "Enchanted creature has \"Whenever ~ attacks, if its toughness is 3 or less, put a +1/+1 counter on it.\""
        }
    };
    let mut texts = vec!["Enchant creature", effect];
    if name == "Wicked" {
        texts.push(
            "When ~ is put into a graveyard from the battlefield, each opponent loses 1 life.",
        );
    }
    texts
}

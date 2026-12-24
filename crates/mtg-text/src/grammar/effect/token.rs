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

pub(crate) fn predefined_token_verb(
    word: &str,
    count: ValueAst,
    player: SubjectAst,
    combat: Option<crate::ast::CombatEntryAst>,
) -> Result<Option<VerbAst>, ParseError> {
    let Some(rules_texts) = predefined_token_abilities(word) else {
        return Ok(None);
    };
    let abilities = rules_texts
        .iter()
        .map(|text| crate::grammar::sentence::parse_embedded_ability(text))
        .collect::<Result<Vec<_>, _>>()?;
    let subtype = lookup_subtype(word).unwrap_or_else(|| capitalize(word));
    let colors = if word == "heartwood" {
        vec![Color::Red, Color::Green]
    } else {
        Vec::new()
    };
    Ok(Some(VerbAst::CreateToken {
        supertypes: Vec::new(),
        attach_to: None,
        count,
        power: 0,
        toughness: 0,
        colors,
        subtypes: vec![subtype],
        card_types: vec![CardType::Artifact],
        keywords: if word == "vibranium" {
            vec![mtg_ir::KeywordId::Indestructible]
        } else {
            Vec::new()
        },
        abilities,
        name: None,
        player,
        combat,
    }))
}

pub(crate) fn parse_create_token(
    stream: &mut TokenStream,
    default_player: SubjectAst,
) -> Result<VerbAst, ParseError> {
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
    let leading_combat =
        crate::grammar::effect::combat_entry::parse_combat_entry(stream).or_else(|| {
            stream
                .match_word("tapped")
                .then_some(crate::ast::CombatEntryAst::Tapped)
        });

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

    if let Some(word) = stream.peek_word().map(str::to_lowercase) {
        let cp = stream.checkpoint();
        stream.next();
        if matches!(stream.peek_word(), Some("token" | "tokens")) {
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
            if predefined_token_abilities(&word).is_some() {
                stream.next();
                let combat = crate::grammar::effect::combat_entry::parse_combat_entry(stream);
                if let Some(verb) =
                    predefined_token_verb(&word, count.clone(), default_player.clone(), combat)?
                {
                    return Ok(verb);
                }
            }
            if matches!(word.as_str(), "junk" | "map") {
                return Err(ParseError::Unparsed(format!("{word} token not supported")));
            }
        }
        stream.restore(cp);
    }

    let (power, toughness) = if let Some(Token::BasePt(p, t)) = stream.peek_token() {
        let p_val = *p;
        let t_val = *t;
        stream.next();
        (p_val, t_val)
    } else {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    };

    let mut colors = Vec::new();
    let mut subtypes = Vec::new();
    let mut card_types = Vec::new();
    let mut keywords = Vec::new();
    let mut abilities = Vec::new();

    enum TokenDescriptor {
        Color(Color),
        Colorless,
        CardType(CardType),
        Subtype(String),
    }

    fn classify_token_word(w_lower: &str, source: Option<&str>) -> Option<TokenDescriptor> {
        if let Some(c) = parse_color(w_lower) {
            Some(TokenDescriptor::Color(c))
        } else if w_lower == "colorless" {
            Some(TokenDescriptor::Colorless)
        } else if let Some(ct) = parse_card_type(w_lower) {
            Some(TokenDescriptor::CardType(ct))
        } else {
            lookup_or_capitalized_subtype(w_lower, source).map(TokenDescriptor::Subtype)
        }
    }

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
        match classify_token_word(&w_lower, stream.peek_source()) {
            Some(TokenDescriptor::Color(c)) => {
                if !colors.contains(&c) {
                    colors.push(c);
                }
            }
            Some(TokenDescriptor::Colorless) => {}
            Some(TokenDescriptor::CardType(ct)) => {
                if !card_types.contains(&ct) {
                    card_types.push(ct);
                }
            }
            Some(TokenDescriptor::Subtype(st)) => subtypes.push(st),
            None => return Err(ParseError::Unparsed(stream.remaining_span())),
        }
        stream.next();
    }

    if card_types.is_empty() {
        card_types.push(CardType::Creature);
    }

    if stream.match_word("with") {
        for grant in parse_grants(stream)? {
            match grant {
                ContinuousModificationAst::AddKeyword(kw) => keywords.push(kw),
                ContinuousModificationAst::AddAbility(ab) => abilities.push(*ab),
                _ => return Err(ParseError::Unparsed(stream.remaining_span())),
            }
        }
    }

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

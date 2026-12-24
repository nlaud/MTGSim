use crate::ast::{
    AbilityAst, CostAst, DeterminerAst, EventPatternAst, HeadNounAst, NounPhraseAst, SentenceAst,
};
use crate::error::ParseError;
use crate::grammar::cost::parse_costs;
use crate::grammar::effect::parse_sentences;
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::{Token, tokenize};
use mtg_ir::KeywordId;
use mtg_ir::trigger::PlayerFilter;

pub(crate) fn parse_cycling_line(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    let mut abilities = Vec::new();
    while let Some(ability) = parse_cycling(stream) {
        abilities.push(ability);
        if !stream.match_exact_token(&Token::Comma) {
            break;
        }
    }
    let _ = stream.match_exact_token(&Token::Period);
    if abilities.is_empty() || stream.has_more() {
        stream.restore(start);
        return None;
    }
    Some(if abilities.len() == 1 {
        abilities.remove(0)
    } else {
        AbilityAst::Multiple(abilities)
    })
}

pub(crate) fn parse_cycling(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    let searched = cycled_type(stream);
    let costs = searched.as_ref().and_then(|_| {
        let dashed = stream.match_exact_token(&Token::Minus);
        if dashed {
            parse_costs(stream).ok()
        } else {
            let Some(Token::Mana(mana)) = stream.peek_token().cloned() else {
                return None;
            };
            stream.next();
            Some(vec![CostAst::Mana(mana)])
        }
    });
    let (Some(searched), Some(mut costs)) = (searched, costs.filter(|costs| !costs.is_empty()))
    else {
        stream.restore(start);
        return None;
    };
    costs.push(CostAst::DiscardSelf);
    Some(AbilityAst::Activated {
        costs,
        effects: effects_of(&searched)?,
        is_mana_ability: false,
        restrictions: Vec::new(),
        keyword: Some(KeywordId::Cycling),
    })
}

fn cycled_type(stream: &mut TokenStream) -> Option<String> {
    let mut searched = String::new();
    for _ in 0..3 {
        let word = stream.peek_source()?.to_lowercase();
        stream.next();
        if let Some(last) = word.strip_suffix("cycling") {
            searched.push_str(last);
            return Some(searched.trim().to_string());
        }
        searched.push_str(&word);
        searched.push(' ');
    }
    None
}

fn printed_word(word: &str) -> String {
    if matches!(word, "basic" | "artifact" | "creature" | "land") {
        return word.to_string();
    }
    let mut letters = word.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn effects_of(searched: &str) -> Option<Vec<SentenceAst>> {
    let text = if searched.is_empty() {
        "draw a card.".to_string()
    } else {
        let article = if searched.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "an"
        } else {
            "a"
        };
        let searched: Vec<String> = searched.split(' ').map(printed_word).collect();
        let searched = searched.join(" ");
        format!(
            "search your library for {article} {searched} card, reveal it, put it into your hand, then shuffle."
        )
    };
    let tokens = tokenize(&text);
    let mut stream = TokenStream::new(&tokens, &text);
    let effects = parse_sentences(&mut stream).ok()?;
    (!stream.has_more()).then_some(effects)
}

fn acting_player(stream: &mut TokenStream) -> Option<PlayerFilter> {
    [
        (&["you"] as &[&str], PlayerFilter::You),
        (&["an", "opponent"], PlayerFilter::Opponent),
        (&["a", "player"], PlayerFilter::Any),
    ]
    .into_iter()
    .find_map(|(words, player)| match_words(stream, words).then_some(player))
}

pub(crate) fn parse_hand_event(
    stream: &mut TokenStream,
) -> Result<Option<(EventPatternAst, bool)>, ParseError> {
    let before_player = stream.checkpoint();
    let Some(player) = acting_player(stream) else {
        return Ok(None);
    };
    let start = stream.checkpoint();
    if stream.match_word("activate")
        && (stream.match_exact_token(&Token::SelfRef) && stream.match_word("'s")
            || match_words(stream, &["this", "creature's"]))
        && match_words(stream, &["outlast", "ability"])
    {
        return Ok(Some((
            EventPatternAst::KeywordActivated {
                player,
                keyword: KeywordId::Outlast,
                of: Some(NounPhraseAst::self_ref()),
            },
            false,
        )));
    }
    stream.restore(start);
    if (stream.match_word("activate") || stream.match_word("activates"))
        && (stream.match_word("a") || stream.match_word("an"))
        && let Some(keyword) = [
            KeywordId::Ninjutsu,
            KeywordId::Cycling,
            KeywordId::Equip,
            KeywordId::Boast,
            KeywordId::Exhaust,
            KeywordId::PowerUp,
        ]
        .into_iter()
        .find(|keyword| stream.match_word(keyword.name()))
        && stream.match_word("ability")
    {
        return Ok(Some((
            EventPatternAst::KeywordActivated {
                player,
                keyword,
                of: None,
            },
            false,
        )));
    }
    stream.restore(start);
    if match_words(
        stream,
        &["activate", "an", "eternalize", "or", "embalm", "ability"],
    ) {
        let activated = [KeywordId::Eternalize, KeywordId::Embalm].map(|keyword| {
            EventPatternAst::KeywordActivated {
                player: player.clone(),
                keyword,
                of: None,
            }
        });
        return Ok(Some((EventPatternAst::AnyOf(activated.to_vec()), false)));
    }
    stream.restore(start);
    let casts = stream.match_word("cast") && stream.match_word("or");
    if !casts {
        stream.restore(start);
    }
    let cycles = stream.match_word("cycle") || stream.match_word("cycles");
    let after_cycle = stream.checkpoint();
    let discards = (!cycles || stream.match_word("or"))
        && (stream.match_word("discard") || stream.match_word("discards"));
    if !discards {
        stream.restore(after_cycle);
        if !cycles {
            stream.restore(before_player);
            return Ok(None);
        }
    }
    let before_count = stream.checkpoint();
    let one_or_more = (stream.match_word("one") || stream.match_exact_token(&Token::Number(1)))
        && stream.match_word("or")
        && stream.match_word("more");
    if !one_or_more {
        stream.restore(before_count);
    }
    let before_cards = stream.checkpoint();
    let cards = if stream.match_word("this") && stream.match_word("card") {
        NounPhraseAst::self_ref()
    } else {
        stream.restore(before_cards);
        parse_noun_phrase(stream)?
    };
    let after_cards = stream.checkpoint();
    if stream.match_word("this") && stream.match_word("way") {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    stream.restore(after_cards);
    let any_card = matches!(cards.head, HeadNounAst::Card)
        && cards.adjectives.is_empty()
        && cards.qualifiers.is_empty()
        && !matches!(
            cards.determiner,
            Some(DeterminerAst::Other | DeterminerAst::Another)
        );
    let event = if discards {
        EventPatternAst::Discards {
            player,
            filter: (!any_card).then_some(cards),
        }
    } else {
        let cycled = EventPatternAst::Cycle {
            player: player.clone(),
            filter: cards.clone(),
        };
        if casts {
            EventPatternAst::AnyOf(vec![
                EventPatternAst::SpellCast {
                    filter: cards,
                    caster: player,
                    order: None,
                    from_zone: None,
                },
                cycled,
            ])
        } else {
            cycled
        }
    };
    Ok(Some((event, one_or_more)))
}

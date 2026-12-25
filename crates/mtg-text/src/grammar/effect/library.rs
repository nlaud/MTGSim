use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::{parse_noun_phrase, parse_qualifiers, parse_value};
use crate::grammar::stream::TokenStream;
use crate::registry::lookup_or_capitalized_subtype;
use crate::tokenize::Token;
use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::effect::{CardToPlay, LibraryCardDest, LibraryPosition, LibraryRestDest, RevealZone};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::Value;

pub(crate) fn parse_discard_hand(stream: &mut TokenStream, subject: SubjectAst) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if (stream.match_word("their") || stream.match_word("your")) && stream.match_word("hand") {
        return Some(VerbAst::DiscardHand { player: subject });
    }
    stream.restore(cp);
    None
}

pub(crate) fn parse_play_card_if_able(stream: &mut TokenStream) -> Option<CardToPlay> {
    let start = stream.checkpoint();
    let mut says = |words: &str| {
        let found = words.split(' ').all(|word| stream.match_word(word));
        let _ = stream.match_exact_token(&Token::Comma) || stream.match_exact_token(&Token::Period);
        found
    };
    let from = if says("reveals a card at random from their hand") {
        CardToPlay::RandomInHand
    } else if says("exiles the top card of their library") {
        CardToPlay::TopOfLibrary
    } else {
        stream.restore(start);
        return None;
    };
    if says("if it's a land card")
        && (says("the player puts it onto the battlefield")
            || says("that player puts it onto the battlefield"))
        && says("otherwise")
        && (says("the player casts it without paying its mana cost if able")
            || says("they cast it without paying its mana cost if able"))
    {
        return Some(from);
    }
    stream.restore(start);
    None
}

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

fn parse_single_type_filter(stream: &mut TokenStream) -> Option<Filter> {
    let cp = stream.checkpoint();
    if stream.match_word("nonland") {
        return Some(Filter::Not(Box::new(Filter::HasType(CardType::Land))));
    }
    if stream.match_word("basic") {
        if stream.match_word("land") || stream.match_word("lands") {
            return Some(Filter::And(vec![
                Filter::HasSupertype(SuperType::Basic),
                Filter::HasType(CardType::Land),
            ]));
        }
        return Some(Filter::HasSupertype(SuperType::Basic));
    }
    if stream.match_word("historic") {
        return Some(Filter::Or(vec![
            Filter::HasType(CardType::Artifact),
            Filter::HasSupertype(SuperType::Legendary),
            Filter::HasSubtype("Saga".to_string()),
        ]));
    }
    let types = [
        ("creature", CardType::Creature),
        ("creatures", CardType::Creature),
        ("artifact", CardType::Artifact),
        ("artifacts", CardType::Artifact),
        ("enchantment", CardType::Enchantment),
        ("enchantments", CardType::Enchantment),
        ("land", CardType::Land),
        ("lands", CardType::Land),
        ("instant", CardType::Instant),
        ("instants", CardType::Instant),
        ("sorcery", CardType::Sorcery),
        ("sorceries", CardType::Sorcery),
        ("planeswalker", CardType::Planeswalker),
        ("planeswalkers", CardType::Planeswalker),
        ("battle", CardType::Battle),
        ("battles", CardType::Battle),
    ];
    for (word, ty) in types {
        if stream.match_word(word) {
            return Some(Filter::HasType(ty));
        }
    }
    if stream.match_word("permanent") || stream.match_word("permanents") {
        return Some(Filter::Or(vec![
            Filter::HasType(CardType::Creature),
            Filter::HasType(CardType::Artifact),
            Filter::HasType(CardType::Enchantment),
            Filter::HasType(CardType::Land),
            Filter::HasType(CardType::Planeswalker),
            Filter::HasType(CardType::Battle),
        ]));
    }
    if let Some(word) = stream.peek_word() {
        let low = word.to_ascii_lowercase();
        let stop = [
            "card",
            "cards",
            "from",
            "into",
            "onto",
            "and",
            "or",
            "with",
            "that",
            "you",
            "your",
            "their",
            "the",
            "a",
            "an",
            "in",
            "on",
            "to",
            "until",
            "then",
            "revealed",
            "named",
            "put",
            "reveal",
            "shuffle",
            "exile",
            "discard",
            "sacrifice",
        ];
        if !stop.contains(&low.as_str())
            && let Some(subtype) = lookup_or_capitalized_subtype(&low, stream.peek_source())
        {
            stream.next();
            return Some(Filter::HasSubtype(subtype));
        }
    }
    stream.restore(cp);
    None
}

fn parse_card_filter_until_card(stream: &mut TokenStream) -> Option<(Option<Filter>, bool)> {
    let cp = stream.checkpoint();
    let mut parts: Vec<Filter> = Vec::new();
    let mut saw_legendary = false;
    if stream.match_word("legendary") {
        saw_legendary = true;
    }
    let mut or_parts: Vec<Filter> = Vec::new();
    while let Some(f) = parse_single_type_filter(stream) {
        let cp_or = stream.checkpoint();
        if stream.match_word("or") {
            or_parts.push(f);
            continue;
        }
        if stream.match_exact_token(&Token::Comma) {
            let cp_or2 = stream.checkpoint();
            if stream.match_word("or") {
                or_parts.push(f);
                continue;
            }
            stream.restore(cp_or2);
        }
        stream.restore(cp_or);
        if !or_parts.is_empty() {
            or_parts.push(f);
            parts.push(Filter::Or(std::mem::take(&mut or_parts)));
        } else {
            parts.push(f);
        }
        if stream.match_word("card") || stream.match_word("cards") {
            return Some((finish_card_filter(stream, parts, saw_legendary), false));
        }
    }
    if stream.match_word("card") || stream.match_word("cards") {
        return Some((finish_card_filter(stream, parts, saw_legendary), false));
    }
    stream.restore(cp);
    None
}

fn finish_card_filter(
    stream: &mut TokenStream,
    mut parts: Vec<Filter>,
    saw_legendary: bool,
) -> Option<Filter> {
    if saw_legendary {
        parts.insert(0, Filter::HasSupertype(SuperType::Legendary));
    }
    let cp = stream.checkpoint();
    if stream.match_word("with")
        && stream.match_word("the")
        && stream.match_word("chosen")
        && stream.match_word("name")
    {
        parts.push(Filter::ChosenName);
    } else {
        stream.restore(cp);
        if let Some(quality) = parse_printed_quality(stream) {
            parts.push(quality);
        } else {
            stream.restore(cp);
        }
    }
    match parts.len() {
        0 => None,
        1 => parts.into_iter().next(),
        _ => Some(Filter::And(parts)),
    }
}

fn parse_printed_quality(stream: &mut TokenStream) -> Option<Filter> {
    let qualifiers = parse_qualifiers(stream).ok()?;
    if qualifiers.is_empty() {
        return None;
    }
    let quality = crate::lower::lower_card_filter(&NounPhraseAst {
        determiner: None,
        adjectives: Vec::new(),
        head: HeadNounAst::Card,
        qualifiers,
    })
    .ok()?;
    is_printed_quality(&quality).then_some(quality)
}

fn is_printed_quality(filter: &Filter) -> bool {
    match filter {
        Filter::HasKeyword(_) => true,
        Filter::PropertyCompare { value, .. } => matches!(**value, Value::Fixed(_)),
        Filter::And(filters) => filters.iter().all(is_printed_quality),
        _ => false,
    }
}

fn parse_optional_count(stream: &mut TokenStream) -> (ValueAst, bool) {
    let up_to = stream.match_word("up") && stream.match_word("to");
    if stream.match_word("a") || stream.match_word("an") {
        return (ValueAst::Fixed(1), up_to);
    }
    if stream.match_word("one") || stream.match_exact_token(&Token::Number(1)) {
        return (ValueAst::Fixed(1), up_to);
    }
    if let Ok(v) = parse_value(stream) {
        return (v, up_to);
    }
    (ValueAst::Fixed(1), up_to)
}

fn parse_dest_clause(stream: &mut TokenStream) -> Option<(LibraryCardDest, bool)> {
    let cp = stream.checkpoint();
    if stream.match_word("onto") && stream.match_word("the") && stream.match_word("battlefield") {
        let tapped = stream.match_word("tapped");
        return Some((LibraryCardDest::Battlefield, tapped));
    }
    if stream.match_word("into") {
        let _ = stream.match_word("your")
            || stream.match_word("their")
            || stream.match_word("its") && stream.match_word("owner's");
        if stream.match_word("hand") {
            return Some((LibraryCardDest::Hand, false));
        }
        if stream.match_word("graveyard") {
            return Some((LibraryCardDest::Graveyard, false));
        }
        if stream.match_word("exile") {
            return Some((LibraryCardDest::Exile, false));
        }
    }
    if stream.match_word("on")
        && stream.match_word("top")
        && (stream.match_word("of")
            && (stream.match_word("your")
                || stream.match_word("their")
                || stream.match_word("that")
                || stream.match_word("its"))
            && (stream.match_word("library")
                || stream.match_word("owner's") && stream.match_word("library"))
            || true)
    {
        return Some((LibraryCardDest::TopOfLibrary, false));
    }
    stream.restore(cp);
    None
}

fn parse_rest_clause(stream: &mut TokenStream) -> Option<LibraryRestDest> {
    let cp = stream.checkpoint();
    let _ = stream.match_word("and") || stream.match_word("then");
    let _ = stream.match_word("put");
    if stream.match_word("the")
        && (stream.match_word("rest") || stream.match_word("other") && stream.match_word("cards"))
        || stream.match_word("all") && stream.match_word("other") && stream.match_word("cards")
    {
        let _ =
            stream.match_word("revealed") && stream.match_word("this") && stream.match_word("way");
        let _ = stream.match_word("of") && stream.match_word("the") && stream.match_word("cards");
        if stream.match_word("on")
            && stream.match_word("the")
            && stream.match_word("bottom")
            && stream.match_word("of")
            && (stream.match_word("your") || stream.match_word("their"))
            && stream.match_word("library")
        {
            if stream.match_word("in") {
                if stream.match_word("a")
                    && stream.match_word("random")
                    && stream.match_word("order")
                {
                    return Some(LibraryRestDest::BottomRandomOrder);
                }
                if stream.match_word("any") && stream.match_word("order") {
                    return Some(LibraryRestDest::BottomAnyOrder);
                }
            }
            return Some(LibraryRestDest::BottomAnyOrder);
        }
        if stream.match_word("into")
            && (stream.match_word("your") || stream.match_word("their"))
            && stream.match_word("graveyard")
        {
            return Some(LibraryRestDest::Graveyard);
        }
        if stream.match_word("into") && stream.match_word("exile") {
            return Some(LibraryRestDest::Exile);
        }
    }
    stream.restore(cp);
    None
}

pub(crate) fn parse_library_verb(
    stream: &mut TokenStream,
    subject: &SubjectAst,
    allow_may: bool,
) -> Option<VerbAst> {
    if let Some(v) = parse_scry(stream, subject) {
        return Some(v);
    }
    if let Some(v) = parse_surveil(stream, subject) {
        return Some(v);
    }
    if let Some(v) = parse_fateseal(stream, subject) {
        return Some(v);
    }
    if let Some(v) = parse_shuffle(stream, subject) {
        return Some(v);
    }
    if let Some(v) = parse_search_library(stream, subject, allow_may) {
        return Some(v);
    }
    if let Some(v) = parse_look_at_top(stream, subject) {
        return Some(v);
    }
    if let Some(v) = parse_reveal_library(stream, subject) {
        return Some(v);
    }
    if let Some(v) = parse_goad(stream) {
        return Some(v);
    }
    None
}

fn parse_scry(stream: &mut TokenStream, subject: &SubjectAst) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if stream.match_word("scry") || stream.match_word("scries") {
        if let Ok(count) = parse_value(stream) {
            return Some(VerbAst::Scry {
                count,
                player: subject.clone(),
            });
        }
    }
    stream.restore(cp);
    None
}

fn parse_surveil(stream: &mut TokenStream, subject: &SubjectAst) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if stream.match_word("surveil") || stream.match_word("surveils") {
        if let Ok(count) = parse_value(stream) {
            return Some(VerbAst::Surveil {
                count,
                player: subject.clone(),
            });
        }
    }
    stream.restore(cp);
    None
}

fn parse_fateseal(stream: &mut TokenStream, subject: &SubjectAst) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if stream.match_word("fateseal") || stream.match_word("fateseals") {
        if let Ok(count) = parse_value(stream) {
            return Some(VerbAst::Fateseal {
                count,
                player: subject.clone(),
            });
        }
    }
    stream.restore(cp);
    None
}

fn parse_shuffle(stream: &mut TokenStream, subject: &SubjectAst) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if !(stream.match_word("shuffle") || stream.match_word("shuffles")) {
        return None;
    }
    let cp_lib = stream.checkpoint();
    if (stream.match_word("your")
        || stream.match_word("their")
        || stream.match_word("his") && stream.match_word("or") && stream.match_word("her"))
        && stream.match_word("library")
    {
        return Some(VerbAst::Shuffle {
            player: subject.clone(),
            optional: false,
        });
    }
    stream.restore(cp_lib);
    if (stream.match_word("it")
        || stream.match_word("this")
            && (stream.match_word("creature")
                || stream.match_word("permanent")
                || stream.match_word("artifact")
                || stream.match_word("enchantment")))
        && stream.match_word("into")
        && stream.match_word("its")
        && stream.match_word("owner's")
        && stream.match_word("library")
    {
        return Some(VerbAst::ShuffleIntoLibrary {
            cards: None,
            player: subject.clone(),
        });
    }
    stream.restore(cp_lib);
    if let Ok(cards) = parse_noun_phrase(stream)
        && stream.match_word("from")
        && stream.match_word("your")
        && stream.match_word("graveyard")
        && stream.match_word("into")
        && stream.match_word("your")
        && stream.match_word("library")
    {
        return Some(VerbAst::ShuffleIntoLibrary {
            cards: Some(cards),
            player: subject.clone(),
        });
    }
    stream.restore(cp_lib);
    if matches!(
        stream.peek_token(),
        None | Some(Token::Period | Token::Comma)
    ) {
        return Some(VerbAst::Shuffle {
            player: subject.clone(),
            optional: false,
        });
    }
    stream.restore(cp);
    None
}

fn parse_search_library(
    stream: &mut TokenStream,
    subject: &SubjectAst,
    allow_may: bool,
) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    let _ = allow_may;
    if !(stream.match_word("search") || stream.match_word("searches")) {
        return None;
    }
    let mut library_owner = subject.clone();
    let mut also_graveyard = false;
    let mut outside_game = false;
    if stream.match_word("outside") && stream.match_word("the") && stream.match_word("game") {
        outside_game = true;
    } else if stream.match_word("your") || stream.match_word("their") {
        if !stream.match_word("library") {
            stream.restore(cp);
            return None;
        }
        let cp_gy = stream.checkpoint();
        if stream.match_word("and")
            && stream.match_exact_token(&Token::Symbol('/'))
            && stream.match_word("or")
            && stream.match_word("graveyard")
        {
            also_graveyard = true;
        } else {
            stream.restore(cp_gy);
        }
    } else if stream.match_word("target") {
        if stream.match_word("opponent") || stream.match_word("opponent's") {
            library_owner = SubjectAst::TargetOpponent;
        } else if stream.match_word("player") || stream.match_word("player's") {
            library_owner = SubjectAst::TargetPlayer(Box::new(NounPhraseAst {
                determiner: Some(DeterminerAst::Target),
                adjectives: Vec::new(),
                head: HeadNounAst::Player,
                qualifiers: Vec::new(),
            }));
        } else {
            stream.restore(cp);
            return None;
        }
        let _ = stream.match_word("s");
        if !stream.match_word("library") {
            stream.restore(cp);
            return None;
        }
    } else {
        stream.restore(cp);
        return None;
    }
    if !stream.match_word("for") {
        stream.restore(cp);
        return None;
    }
    let (count, up_to) = parse_optional_count(stream);
    let Some((filter, undefined_quality)) = parse_card_filter_until_card(stream) else {
        stream.restore(cp);
        return None;
    };
    let mut reveal = false;
    let mut dest = LibraryCardDest::Hand;
    let mut tapped = false;
    let mut shuffle = false;
    let mut shuffle_before_put = false;
    let mut saw_put = false;
    loop {
        let _ = stream.match_exact_token(&Token::Comma);
        let _ = stream.match_word("and");
        let cp_step = stream.checkpoint();
        if stream.match_word("then") && stream.match_word("shuffle") {
            if !saw_put {
                shuffle_before_put = true;
            }
            shuffle = true;
            let _ = (stream.match_word("your") || stream.match_word("their"))
                && stream.match_word("library");
            continue;
        }
        stream.restore(cp_step);
        let cp_step = stream.checkpoint();
        if stream.match_word("reveal") && (stream.match_word("it") || stream.match_word("them")) {
            reveal = true;
            continue;
        }
        stream.restore(cp_step);
        let cp_step = stream.checkpoint();
        if stream.match_word("shuffle") {
            if !saw_put {
                shuffle_before_put = true;
            }
            shuffle = true;
            let _ = (stream.match_word("your") || stream.match_word("their"))
                && stream.match_word("library");
            continue;
        }
        stream.restore(cp_step);
        let cp_step = stream.checkpoint();
        let _ = stream.match_word("then");
        if stream.match_word("put")
            && (stream.match_word("it")
                || stream.match_word("them")
                || (stream.match_word("that") && stream.match_word("card"))
                || (stream.match_word("those") && stream.match_word("cards")))
            && let Some((d, tap)) = parse_dest_clause(stream)
        {
            dest = d;
            tapped = tap;
            saw_put = true;
            continue;
        }
        stream.restore(cp_step);
        break;
    }
    Some(VerbAst::SearchLibrary {
        searcher: subject.clone(),
        library_owner,
        filter,
        count,
        up_to,
        reveal,
        dest,
        tapped,
        shuffle,
        shuffle_before_put,
        also_graveyard,
        may: false,
        undefined_quality,
        outside_game,
    })
}

fn parse_look_at_top(stream: &mut TokenStream, subject: &SubjectAst) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if !(stream.match_word("look") || stream.match_word("looks"))
        || !stream.match_word("at")
        || !stream.match_word("the")
        || !stream.match_word("top")
    {
        stream.restore(cp);
        return None;
    }
    let count = if stream.match_word("card") {
        ValueAst::Fixed(1)
    } else if let Ok(v) = parse_value(stream) {
        if !(stream.match_word("cards") || stream.match_word("card")) {
            stream.restore(cp);
            return None;
        }
        v
    } else {
        stream.restore(cp);
        return None;
    };
    if !(stream.match_word("of")
        && (stream.match_word("your") || stream.match_word("their"))
        && stream.match_word("library"))
    {
        stream.restore(cp);
        return None;
    }
    let mut pick_count = ValueAst::Fixed(0);
    let mut up_to = false;
    let mut filter = None;
    let mut reveal = false;
    let mut chosen_to = LibraryCardDest::Hand;
    let mut rest_to = LibraryRestDest::TopAnyOrder;
    let mut tapped = false;
    let mut shuffle = false;

    let cp_cont = stream.checkpoint();
    let _ = stream.match_exact_token(&Token::Period) || stream.match_exact_token(&Token::Comma);
    let _ = stream.match_word("then");
    if stream.match_word("put") && stream.match_word("them") && stream.match_word("back") {
        let _ = stream.match_word("in") && stream.match_word("any") && stream.match_word("order");
        return Some(VerbAst::LookAtTop {
            player: subject.clone(),
            count,
            pick_count: ValueAst::Fixed(0),
            up_to: false,
            filter: None,
            reveal: false,
            reveal_all: false,
            chosen_to: LibraryCardDest::TopOfLibrary,
            rest_to: LibraryRestDest::TopAnyOrder,
            tapped: false,
            plus_counters: 0,
            hexproof_until_next_turn: false,
            shuffle: false,
        });
    }
    stream.restore(cp_cont);

    let cp_cont = stream.checkpoint();
    if stream.match_exact_token(&Token::Period) {
        if stream.match_word("you") && stream.match_word("may") && stream.match_word("reveal") {
            reveal = true;
            let (pc, ut) = parse_optional_count(stream);
            pick_count = pc;
            up_to = ut;
            if let Some((f, _)) = parse_card_filter_until_card(stream) {
                filter = f;
            }
            let _ = stream.match_word("from")
                && stream.match_word("among")
                && stream.match_word("them");
            let _ = stream.match_word("and") && stream.match_word("put");
            let _ = stream.match_word("it") || stream.match_word("them");
            if let Some((d, tap)) = parse_dest_clause(stream) {
                chosen_to = d;
                tapped = tap;
            }
            let _ = stream.match_exact_token(&Token::Period);
            if let Some(rd) = parse_rest_clause(stream) {
                rest_to = rd;
            }
        } else if stream.match_word("put") {
            let (pc, ut) = parse_optional_count(stream);
            pick_count = pc;
            up_to = ut;
            let _ = stream.match_word("of") && stream.match_word("them");
            if let Some((f, _)) = parse_card_filter_until_card(stream) {
                filter = f;
                let _ = stream.match_word("from")
                    && stream.match_word("among")
                    && stream.match_word("them");
            }
            if let Some((d, tap)) = parse_dest_clause(stream) {
                chosen_to = d;
                tapped = tap;
            }
            if let Some(rd) = parse_rest_clause(stream) {
                rest_to = rd;
            } else {
                let _ = stream.match_exact_token(&Token::Period);
                if let Some(rd) = parse_rest_clause(stream) {
                    rest_to = rd;
                }
            }
            let cp_sh = stream.checkpoint();
            let _ = stream.match_exact_token(&Token::Period);
            if stream.match_word("then") && stream.match_word("shuffle") {
                shuffle = true;
            } else {
                stream.restore(cp_sh);
            }
        } else {
            stream.restore(cp_cont);
        }
    } else {
        stream.restore(cp_cont);
    }

    Some(VerbAst::LookAtTop {
        player: subject.clone(),
        count,
        pick_count,
        up_to,
        filter,
        reveal,
        reveal_all: false,
        chosen_to,
        rest_to,
        tapped,
        plus_counters: 0,
        hexproof_until_next_turn: false,
        shuffle,
    })
}

fn parse_reveal_library(stream: &mut TokenStream, subject: &SubjectAst) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if !(stream.match_word("reveal") || stream.match_word("reveals")) {
        return None;
    }
    if (stream.match_word("their") || stream.match_word("your")) && stream.match_word("hand") {
        return Some(VerbAst::RevealCards {
            count: ValueAst::Fixed(i64::MAX),
            player: subject.clone(),
            zone: RevealZone::Hand,
        });
    }
    stream.restore(cp);
    let _ = stream.match_word("reveal") || stream.match_word("reveals");

    if stream.match_word("cards")
        && stream.match_word("from")
        && stream.match_word("the")
        && stream.match_word("top")
        && stream.match_word("of")
        && (stream.match_word("your") || stream.match_word("their"))
        && stream.match_word("library")
        && stream.match_word("until")
        && stream.match_word("you")
        && stream.match_word("reveal")
    {
        let (count, _) = parse_optional_count(stream);
        let Some((Some(filter), _)) = parse_card_filter_until_card(stream) else {
            stream.restore(cp);
            return None;
        };
        let mut found_to = LibraryCardDest::Hand;
        let mut rest_to = LibraryRestDest::BottomRandomOrder;
        let mut put_all_revealed = false;
        let _ = stream.match_exact_token(&Token::Period) || stream.match_exact_token(&Token::Comma);
        let _ = stream.match_word("then");
        if stream.match_word("put") {
            if stream.match_word("all")
                && stream.match_word("cards")
                && stream.match_word("revealed")
                && stream.match_word("this")
                && stream.match_word("way")
            {
                put_all_revealed = true;
                if let Some((d, _)) = parse_dest_clause(stream) {
                    found_to = d;
                }
            } else {
                let _ = stream.match_word("that") && stream.match_word("card")
                    || stream.match_word("those") && stream.match_word("cards")
                    || stream.match_word("it")
                    || stream.match_word("them");
                if let Some((d, _)) = parse_dest_clause(stream) {
                    found_to = d;
                }
                if let Some(rd) = parse_rest_clause(stream) {
                    rest_to = rd;
                }
            }
        }
        return Some(VerbAst::RevealUntil {
            player: subject.clone(),
            filter,
            count,
            found_to,
            rest_to,
            put_all_revealed,
        });
    }
    stream.restore(cp);
    let _ = stream.match_word("reveal") || stream.match_word("reveals");

    if stream.match_word("the") && stream.match_word("top") {
        let count = if stream.match_word("card") {
            ValueAst::Fixed(1)
        } else if let Ok(v) = parse_value(stream) {
            if !(stream.match_word("cards") || stream.match_word("card")) {
                stream.restore(cp);
                return None;
            }
            v
        } else {
            stream.restore(cp);
            return None;
        };
        if !(stream.match_word("of")
            && (stream.match_word("your") || stream.match_word("their"))
            && stream.match_word("library"))
        {
            stream.restore(cp);
            return None;
        }
        let cp_all = stream.checkpoint();
        if stream.match_word("and")
            && stream.match_word("put")
            && (stream.match_word("them") || stream.match_word("it"))
            && stream.match_word("into")
            && stream.match_word("your")
            && stream.match_word("hand")
        {
            return Some(VerbAst::LookAtTop {
                player: subject.clone(),
                count,
                pick_count: ValueAst::Fixed(0),
                up_to: false,
                filter: None,
                reveal: true,
                reveal_all: true,
                chosen_to: LibraryCardDest::Hand,
                rest_to: LibraryRestDest::Hand,
                tapped: false,
                plus_counters: 0,
                hexproof_until_next_turn: false,
                shuffle: false,
            });
        }
        stream.restore(cp_all);

        let cp_throne = stream.checkpoint();
        if stream.match_exact_token(&Token::Period) && stream.match_word("put") {
            let (pick_count, up_to) = parse_optional_count(stream);
            let filter = parse_card_filter_until_card(stream).and_then(|(f, _)| f);
            let _ = stream.match_word("from")
                && stream.match_word("among")
                && stream.match_word("them");
            let mut chosen_to = LibraryCardDest::Hand;
            let mut tapped = false;
            if let Some((d, tap)) = parse_dest_clause(stream) {
                chosen_to = d;
                tapped = tap;
            }
            let mut plus_counters = 0u32;
            let mut hexproof_until_next_turn = false;
            let mut shuffle = false;
            let cp_c = stream.checkpoint();
            if stream.match_word("with") {
                if let Ok(ValueAst::Fixed(n)) = parse_value(stream) {
                    if stream.match_exact_token(&Token::PtModifier(1, 1))
                        && (stream.match_word("counters") || stream.match_word("counter"))
                    {
                        plus_counters = n as u32;
                        let _ = stream.match_word("on") && stream.match_word("it");
                    } else {
                        stream.restore(cp_c);
                    }
                } else {
                    stream.restore(cp_c);
                }
            }
            let cp_hx = stream.checkpoint();
            let _ = stream.match_exact_token(&Token::Period);
            if stream.match_word("it")
                && stream.match_word("gains")
                && stream.match_word("hexproof")
                && stream.match_word("until")
                && stream.match_word("your")
                && stream.match_word("next")
                && stream.match_word("turn")
            {
                hexproof_until_next_turn = true;
            } else {
                stream.restore(cp_hx);
            }
            let cp_sh = stream.checkpoint();
            let _ = stream.match_exact_token(&Token::Period);
            if stream.match_word("then") && stream.match_word("shuffle") {
                shuffle = true;
            } else {
                stream.restore(cp_sh);
            }
            return Some(VerbAst::LookAtTop {
                player: subject.clone(),
                count,
                pick_count,
                up_to,
                filter,
                reveal: true,
                reveal_all: true,
                chosen_to,
                rest_to: LibraryRestDest::ShuffleIntoLibrary,
                tapped,
                plus_counters,
                hexproof_until_next_turn,
                shuffle,
            });
        }
        stream.restore(cp_throne);

        return Some(VerbAst::RevealCards {
            count,
            player: subject.clone(),
            zone: RevealZone::TopOfLibrary,
        });
    }
    stream.restore(cp);
    None
}

fn parse_goad(stream: &mut TokenStream) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if stream.match_word("goad") {
        if let Ok(target) = parse_noun_phrase(stream) {
            return Some(VerbAst::Goad { target });
        }
    }
    stream.restore(cp);
    None
}

pub(crate) fn parse_draw_reveal_may_cast(
    stream: &mut TokenStream,
    subject: &SubjectAst,
    count: &ValueAst,
) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if stream.match_word("and") && stream.match_word("reveal") && stream.match_word("them") {
        let may_cast_one_free = may_cast_one_of_them_free(stream);
        return Some(VerbAst::DrawAndReveal {
            count: count.clone(),
            player: subject.clone(),
            may_cast_one_free,
        });
    }
    stream.restore(cp);
    None
}

pub(super) fn may_cast_one_of_them_free(stream: &mut TokenStream<'_>) -> bool {
    let cp = stream.checkpoint();
    while stream.match_exact_token(&Token::Period) {}
    let offered = ["you", "may", "cast"]
        .into_iter()
        .all(|word| stream.match_word(word))
        && (stream.match_word("one") || stream.match_exact_token(&Token::Number(1)))
        && stream.match_word("of")
        && (stream.match_word("them")
            || (stream.match_word("those") && stream.match_word("cards")))
        && ["without", "paying", "its", "mana", "cost"]
            .into_iter()
            .all(|word| stream.match_word(word));
    if !offered {
        stream.restore(cp);
    }
    offered
}

#[cfg(test)]
mod tests {
    use crate::parse_single_face;

    #[test]
    fn parses_library_and_dungeon_wordings() {
        let cases = [
            "Scry 2.",
            "Surveil 3.",
            "Fateseal 1.",
            "Shuffle your library.",
            "Target opponent reveals their hand.",
            "Search your library for a basic enchantment card, reveal it, put it into your hand, then shuffle.",
            "Search your library for up to three basic artifact cards, put them onto the battlefield tapped, then shuffle.",
            "Look at the top seven cards of your library. Put four of them into your hand and the rest on the bottom of your library in any order.",
            "Look at the top seven cards of your library. You may reveal up to four creature cards from among them and put them into your hand. Put the rest into your graveyard.",
            "Reveal cards from the top of your library until you reveal four enchantment cards. Put those cards into your hand and the rest into your graveyard.",
            "Reveal the top eight cards of your library. Put a creature card from among them onto the battlefield with four +1/+1 counters on it. It gains hexproof until your next turn. Then shuffle.",
            "Draw five cards and reveal them.",
            "Goad target creature.",
            "Each player loses 4 life unless they discard a card.",
            "Each player loses 4 life unless they sacrifice a creature, artifact, or enchantment of their choice.",
            "Discard a card and sacrifice a creature, an artifact, and an enchantment.",
        ];
        for text in cases {
            let parsed = parse_single_face(
                "Test Spell",
                None,
                "Instant",
                Some(text),
                None,
                None,
                None,
                None,
            );
            assert!(parsed.is_ok(), "failed to parse: {text}\nerr: {parsed:?}");
        }
    }
}

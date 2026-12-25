use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::activated_keywords::parse_activated_keyword_line;
use crate::grammar::cost::parse_costs;
use crate::grammar::cycling::parse_cycling_line;
use crate::grammar::effect::pump::try_parse_next_keyword;
use crate::grammar::effect::{
    parse_restrictions, parse_sentence, parse_sentences, skip_unmodeled_regeneration_rider,
};
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::static_ability::parse_static_line;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::{match_words, parse_triggered_line};
use crate::registry::is_deckbuilding_keyword;
use crate::tokenize::Token;
use mtg_ir::KeywordId;

pub fn try_parse_keyword_line(stream: &mut TokenStream) -> Option<Vec<mtg_ir::keyword::KeywordId>> {
    let cp = stream.checkpoint();
    let (keywords, extra) = try_parse_keyword_line_full(stream)?;
    if !extra.is_empty() {
        stream.restore(cp);
        return None;
    }
    Some(keywords)
}

pub fn try_parse_keyword_line_full(
    stream: &mut TokenStream,
) -> Option<(Vec<mtg_ir::keyword::KeywordId>, Vec<KeywordAbilityAst>)> {
    let cp = stream.checkpoint();
    let mut keywords = Vec::new();
    let mut extra = Vec::new();
    let mut matched_any = false;

    while stream.has_more() {
        if stream.peek_token() == Some(&Token::Period) {
            stream.next();
            continue;
        }

        if stream.peek_token() == Some(&Token::Symbol('"'))
            || stream.peek_token() == Some(&Token::Symbol('\''))
        {
            break;
        }
        if matches!(stream.peek_token(), Some(Token::Comma | Token::Semicolon)) {
            stream.next();
            continue;
        }

        let mut matched = false;
        if let Some(abs) = crate::grammar::keyword_ability::parse_keyword_abilities(stream) {
            extra.extend(abs);
            matched = true;
        }
        if !matched && let Some(keyword) = try_parse_next_keyword(stream) {
            keywords.push(keyword);
            matched = true;
        }
        if !matched && let Some(first) = stream.peek_word() {
            let one = first.to_lowercase();
            let two = match stream.peek_at(1).map(|t| &t.token) {
                Some(Token::Word(second)) => format!("{one} {}", second.to_lowercase()),
                _ => String::new(),
            };
            let words = if is_deckbuilding_keyword(&two) {
                2
            } else {
                usize::from(is_deckbuilding_keyword(&one))
            };
            for _ in 0..words {
                stream.next();
            }
            matched = words > 0;
        }

        if !matched {
            stream.restore(cp);
            return None;
        }
        matched_any = true;
    }

    if keywords.is_empty() && extra.is_empty() && !matched_any {
        stream.restore(cp);
        None
    } else {
        Some((keywords, extra))
    }
}

pub fn crew_ability(n: u32, restrictions: Vec<mtg_ir::ActivationRestriction>) -> AbilityAst {
    AbilityAst::Activated {
        costs: vec![CostAst::Crew(n)],
        effects: vec![SentenceAst {
            verbs: vec![VerbAst::BecomesArtifactCreatureUntilEndOfTurn],
            for_each: None,
            where_x: None,
        }],
        is_mana_ability: false,
        restrictions,
        keyword: Some(mtg_ir::KeywordId::Crew),
    }
}

pub fn saddle_ability(n: u32) -> AbilityAst {
    AbilityAst::Activated {
        costs: vec![CostAst::Saddle(n)],
        effects: vec![SentenceAst {
            verbs: vec![VerbAst::BecomeSaddled {
                target: NounPhraseAst::self_ref(),
            }],
            for_each: None,
            where_x: None,
        }],
        is_mana_ability: false,
        restrictions: vec![mtg_ir::ActivationRestriction::SorcerySpeed],
        keyword: Some(KeywordId::Saddle),
    }
}

pub fn parse_embedded_ability(text: &str) -> Result<AbilityAst, ParseError> {
    let text = text.trim().trim_end_matches(',').trim();
    let tokens = crate::tokenize::tokenize(text);
    let mut stream = TokenStream::new(&tokens, text);
    let mut additional = Vec::new();
    if let Some(mut keywords) =
        crate::grammar::keyword_ability::parse_keyword_abilities(&mut stream)
    {
        let _ = stream.match_exact_token(&Token::Period);
        if !stream.has_more() && keywords.len() == 1 {
            return Ok(AbilityAst::Keyword(keywords.remove(0)));
        }
    }
    stream = TokenStream::new(&tokens, text);
    if try_parse_keyword_line(&mut stream).is_some() {
        return Err(ParseError::Unparsed(text.to_string()));
    }
    let parsed = parse_line(&mut stream, &mut additional)?;
    while stream.peek_token() == Some(&Token::Period) {
        stream.next();
    }
    if stream.has_more() || !additional.is_empty() {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    match parsed {
        Some(ability) => Ok(ability),
        None => Err(ParseError::Unparsed(text.to_string())),
    }
}

fn skip_ability_or_flavor_word(stream: &mut TokenStream) {
    let cp = stream.checkpoint();
    let mut words = Vec::new();
    while words.len() < 4 {
        let Some(Token::Word(word)) = stream.peek_token() else {
            break;
        };
        words.push(word.clone());
        stream.next();
    }
    let dash = matches!(
        stream.peek_token(),
        Some(Token::Minus | Token::Symbol('\u{2014}' | '\u{2013}'))
    );
    if words.is_empty() || !dash || dash_words_have_meaning(&words) {
        stream.restore(cp);
        return;
    }
    stream.next();
    let starts_ability = match stream.peek_token() {
        Some(Token::Word(w)) => {
            matches!(
                w.as_str(),
                "whenever"
                    | "when"
                    | "at"
                    | "if"
                    | "as"
                    | "you"
                    | "each"
                    | "creatures"
                    | "this"
                    | "target"
                    | "other"
                    | "starting"
            ) || (matches!(w.as_str(), "sacrifice" | "discard" | "pay") && has_colon(stream))
        }
        Some(Token::SelfRef) => true,
        Some(Token::Mana(_) | Token::TapSymbol) => has_colon(stream),
        _ => false,
    };
    if !starts_ability {
        stream.restore(cp);
    }
}

fn dash_words_have_meaning(words: &[String]) -> bool {
    match words {
        [word] if crate::grammar::layout::parse_roman_numeral(word).is_some() => true,
        [word] => matches!(
            word.as_str(),
            "boast" | "exhaust" | "forecast" | "power-up" | "solved" | "visit"
        ),
        [first, second] => matches!(
            (first.as_str(), second.as_str()),
            ("max", "speed") | ("to", "solve")
        ),
        _ => false,
    }
}

fn parse_boast(
    stream: &mut TokenStream,
    additional_costs: &mut Vec<CostAst>,
) -> Result<Option<AbilityAst>, ParseError> {
    use mtg_ir::ability::ActivationRestriction;
    let start = stream.checkpoint();
    if stream.match_word("boast")
        && stream.match_exact_token(&Token::Minus)
        && let Some(AbilityAst::Activated {
            costs,
            effects,
            is_mana_ability,
            mut restrictions,
            ..
        }) = parse_line(stream, additional_costs)?
    {
        restrictions.extend([
            ActivationRestriction::AttackedThisTurn,
            ActivationRestriction::OncePerTurn,
        ]);
        return Ok(Some(AbilityAst::Activated {
            costs,
            effects,
            is_mana_ability,
            restrictions,
            keyword: Some(KeywordId::Boast),
        }));
    }
    stream.restore(start);
    Ok(None)
}

fn parse_only_once(
    stream: &mut TokenStream,
    additional_costs: &mut Vec<CostAst>,
) -> Result<Option<AbilityAst>, ParseError> {
    let start = stream.checkpoint();
    let keyword = [KeywordId::Exhaust, KeywordId::PowerUp]
        .into_iter()
        .find(|keyword| stream.match_word(keyword.name()));
    if let Some(keyword) = keyword
        && stream.match_exact_token(&Token::Minus)
        && let Some(AbilityAst::Activated {
            costs,
            effects,
            is_mana_ability,
            mut restrictions,
            ..
        }) = parse_line(stream, additional_costs)?
    {
        restrictions.push(mtg_ir::ActivationRestriction::OnlyOnce);
        return Ok(Some(AbilityAst::Activated {
            costs,
            effects,
            is_mana_ability,
            restrictions,
            keyword: Some(keyword),
        }));
    }
    stream.restore(start);
    Ok(None)
}

fn parse_forecast(
    stream: &mut TokenStream,
    additional_costs: &mut Vec<CostAst>,
) -> Result<Option<AbilityAst>, ParseError> {
    use mtg_ir::ability::ActivationRestriction;
    let start = stream.checkpoint();
    if stream.match_word("forecast")
        && stream.match_exact_token(&Token::Minus)
        && let Some(AbilityAst::Activated {
            costs,
            effects,
            is_mana_ability,
            mut restrictions,
            ..
        }) = parse_line(stream, additional_costs)?
        && costs.contains(&CostAst::RevealSelfFromHand)
    {
        restrictions.extend([
            ActivationRestriction::YourUpkeep,
            ActivationRestriction::OncePerTurn,
        ]);
        return Ok(Some(AbilityAst::Activated {
            costs,
            effects,
            is_mana_ability,
            restrictions,
            keyword: Some(KeywordId::Forecast),
        }));
    }
    stream.restore(start);
    Ok(None)
}

fn has_colon(stream: &TokenStream) -> bool {
    std::iter::successors(Some(0), |i| Some(i + 1))
        .map_while(|i| stream.peek_at(i))
        .any(|t| t.token == Token::Colon)
}

pub fn parse_line(
    stream: &mut TokenStream,
    additional_costs: &mut Vec<CostAst>,
) -> Result<Option<AbilityAst>, ParseError> {
    if !stream.has_more() {
        return Ok(None);
    }

    if let Some(forecast) = parse_forecast(stream, additional_costs)? {
        return Ok(Some(forecast));
    }
    if let Some(once) = parse_only_once(stream, additional_costs)? {
        return Ok(Some(once));
    }
    if let Some(boast) = parse_boast(stream, additional_costs)? {
        return Ok(Some(boast));
    }

    skip_ability_or_flavor_word(stream);

    let cp_add_cost = stream.checkpoint();
    if stream.match_word("as")
        && stream.match_word("an")
        && stream.match_word("additional")
        && stream.match_word("cost")
        && stream.match_word("to")
        && stream.match_word("cast")
        && stream.match_exact_token(&Token::SelfRef)
    {
        let _ = stream.match_exact_token(&Token::Comma);
        let costs = match crate::grammar::effect::exile_link::parse_may_exile_cost(stream)
            .or_else(|| crate::grammar::effect::behold_exchange::parse_behold_cost(stream))
            .or_else(|| crate::grammar::keyword_cost::parse_optional_keyword_cost(stream))
        {
            Some(cost) => vec![cost],
            None => parse_costs(stream)?,
        };
        additional_costs.extend(costs);
        let _ = stream.match_exact_token(&Token::Period);
        if !stream.has_more() {
            return Ok(None);
        }
    } else {
        stream.restore(cp_add_cost);
    }

    let cp_enchant = stream.checkpoint();
    if stream.match_word("enchant") {
        if let Ok(np) = parse_noun_phrase(stream) {
            let _ = stream.match_exact_token(&Token::Period);
            if !stream.has_more() {
                let players = match np.head {
                    HeadNounAst::Player => Some(mtg_ir::KeywordQuality::AnyPlayer),
                    HeadNounAst::Opponent => Some(mtg_ir::KeywordQuality::Opponents),
                    _ => None,
                };
                return Ok(Some(match players {
                    Some(quality) => AbilityAst::Keyword(KeywordAbilityAst::with_quality(
                        mtg_ir::KeywordId::Enchant,
                        KeywordQualityAst::Known(quality),
                    )),
                    None => AbilityAst::Enchant(np),
                }));
            }
        }
        stream.restore(cp_enchant);
    }

    if let Some(ability) = parse_equip(stream)
        .or_else(|| parse_cycling_line(stream))
        .or_else(|| parse_activated_keyword_line(stream))
    {
        return Ok(Some(ability));
    }

    let cp_crew = stream.checkpoint();
    let saddles = stream.match_word("saddle");
    if saddles || stream.match_word("crew") {
        let n_opt = match stream.peek_token() {
            Some(Token::Number(n)) => Some(*n as u32),
            Some(Token::Word(w)) => w.parse::<u32>().ok(),
            _ => None,
        };
        if let Some(n) = n_opt {
            stream.next();
            let _ = stream.match_exact_token(&Token::Period);
            if saddles && !stream.has_more() {
                return Ok(Some(saddle_ability(n)));
            }
            let mut restrictions = Vec::new();
            if match_words(stream, &["activate", "only", "once", "each", "turn"]) {
                restrictions.push(mtg_ir::ActivationRestriction::OncePerTurn);
                let _ = stream.match_exact_token(&Token::Period);
            }
            if !saddles && !stream.has_more() {
                return Ok(Some(crew_ability(n, restrictions)));
            }
        }
        stream.restore(cp_crew);
    }

    let cp_combat = stream.checkpoint();
    if stream.match_word("cast") && stream.match_exact_token(&Token::SelfRef) {
        let _ = stream.match_word("only");
        if let Some(timing) = crate::grammar::effect::combat_timing::parse_combat_timing(stream) {
            let _ = stream.match_exact_token(&Token::Period);
            if !stream.has_more() {
                return Ok(Some(AbilityAst::CastOnlyAtCombatTiming(timing)));
            }
        }
    }
    stream.restore(cp_combat);

    let cp_after = stream.checkpoint();
    if stream.match_word("cast") && stream.match_exact_token(&Token::SelfRef) {
        let _ = stream.match_word("only");
        let opponents_turn = stream.match_word("during")
            && stream.match_word("an")
            && (stream.match_word("opponents") || stream.match_word("opponent's"))
            && stream.match_word("turn");
        if stream.match_word("after")
            && (stream.match_word("your") || stream.match_word("their"))
            && stream.match_word("upkeep")
            && stream.match_word("step")
        {
            let _ = stream.match_exact_token(&Token::Period);
            if !stream.has_more() {
                return Ok(Some(AbilityAst::CastOnlyAfterUpkeep { opponents_turn }));
            }
        }
    }
    stream.restore(cp_after);

    for (word, make, kind) in [
        (
            "morph",
            CostAst::Morph as fn(_) -> CostAst,
            Some(KeywordId::Morph),
        ),
        (
            "megamorph",
            CostAst::Megamorph as fn(_) -> CostAst,
            Some(KeywordId::Megamorph),
        ),
        ("disguise", CostAst::Disguise as fn(_) -> CostAst, None),
    ] {
        let cp_face_down = stream.checkpoint();
        if stream.match_word(word) {
            let dashed = stream.match_exact_token(&Token::Minus);
            let priced = dashed || matches!(stream.peek_token(), Some(Token::Mana(_)));
            let costs = priced.then(|| parse_costs(stream).ok()).flatten();
            let _ = stream.match_exact_token(&Token::Period);
            if let Some(costs) = costs
                && !stream.has_more()
            {
                additional_costs.push(make(costs.clone()));
                return Ok(kind.map(|kind| {
                    AbilityAst::Keyword(KeywordAbilityAst {
                        cost: costs,
                        ..KeywordAbilityAst::plain(kind)
                    })
                }));
            }
            stream.restore(cp_face_down);
        }
    }
    {
        let (word, make) = ("mutate", CostAst::Mutate);
        let cp_face_down = stream.checkpoint();
        if stream.match_word(word) {
            if let Some(Token::Mana(mc)) = stream.peek_token() {
                let cost = mc.clone();
                stream.next();
                let _ = stream.match_exact_token(&Token::Period);
                additional_costs.push(make(cost));
                if !stream.has_more() {
                    return Ok(None);
                }
            } else {
                stream.restore(cp_face_down);
            }
        }
    }

    let cp_alt = stream.checkpoint();
    let is_alt = stream.match_word("you") && stream.match_word("may") && stream.match_word("pay");
    if is_alt {
        if let Some(Token::Mana(mc)) = stream.peek_token() {
            let cost = mc.clone();
            stream.next();
            if stream.match_word("rather")
                && stream.match_word("than")
                && stream.match_word("pay")
                && stream.match_exact_token(&Token::SelfRef)
            {
                let _ = stream.match_word("'s") || stream.match_word("s");
                if !(stream.match_word("mana") && stream.match_word("cost")) {
                    return Err(ParseError::Unparsed(stream.remaining_span()));
                }
                let _ = stream.match_exact_token(&Token::Period);
                additional_costs.push(CostAst::Alternative(cost));
                if !stream.has_more() {
                    return Ok(None);
                }
            } else {
                stream.restore(cp_alt);
            }
        } else {
            stream.restore(cp_alt);
        }
    } else {
        stream.restore(cp_alt);
    }

    if let Some(ability) = crate::grammar::layout::parse_saga_chapters(stream)? {
        return Ok(Some(ability));
    }

    let cp_ind = stream.checkpoint();
    if stream.match_word("color")
        && stream.match_word("indicator")
        && stream.match_exact_token(&Token::Colon)
    {
        let mut colors = Vec::new();
        while stream.has_more() {
            if stream.match_exact_token(&Token::Period) {
                break;
            }
            if stream.match_exact_token(&Token::Comma) || stream.match_word("and") {
                continue;
            }
            if let Some(w) = stream.peek_word() {
                let col = match w.to_lowercase().as_str() {
                    "white" => Some(mtg_ir::mana::Color::White),
                    "blue" => Some(mtg_ir::mana::Color::Blue),
                    "black" => Some(mtg_ir::mana::Color::Black),
                    "red" => Some(mtg_ir::mana::Color::Red),
                    "green" => Some(mtg_ir::mana::Color::Green),
                    _ => None,
                };
                if let Some(c) = col {
                    stream.next();
                    if !colors.contains(&c) {
                        colors.push(c);
                    }
                    continue;
                }
            }
            break;
        }
        if !colors.is_empty() && !stream.has_more() {
            return Ok(Some(AbilityAst::ColorIndicator(colors)));
        }
        stream.restore(cp_ind);
    }

    let mut has_colon = false;
    let mut in_quotes = false;
    let mut peek_idx = 0;
    while let Some(tok) = stream.peek_at(peek_idx) {
        if tok.token == Token::Symbol('"') {
            in_quotes = !in_quotes;
        } else if !in_quotes {
            if tok.token == Token::Colon {
                has_colon = true;
                break;
            }
            if tok.token == Token::Period {
                break;
            }
        }
        peek_idx += 1;
    }

    if has_colon {
        let costs = parse_costs(stream)?;
        if !stream.match_exact_token(&Token::Colon) {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        let mut sentences = Vec::new();
        let mut restrictions = Vec::new();

        while stream.has_more() {
            if stream.peek_token() == Some(&Token::Period) {
                stream.next();
                continue;
            }
            let restrs = parse_restrictions(stream);
            if !restrs.is_empty() {
                restrictions.extend(restrs);
                continue;
            }
            if skip_unmodeled_regeneration_rider(stream) {
                continue;
            }
            let prev_pos = stream.checkpoint();
            let sentence = parse_sentence(stream)?;
            if stream.pos() == prev_pos {
                return Err(ParseError::Unparsed(stream.remaining_span()));
            }
            sentences.push(sentence);
        }

        let is_mana_ability = sentences
            .iter()
            .any(|s| s.verbs.iter().any(|v| matches!(v, VerbAst::AddMana { .. })));
        return Ok(Some(AbilityAst::Activated {
            costs,
            effects: sentences,
            is_mana_ability,
            restrictions,
            keyword: None,
        }));
    }

    if let Some(special) = try_parse_special_action(stream)? {
        return Ok(Some(special));
    }
    if let Some(exert) = crate::grammar::exert::parse_exert_as_it_attacks(stream)? {
        return Ok(Some(exert));
    }
    if let Some(emblem) = crate::grammar::transform::parse_emblem_as_it_transforms(stream)? {
        return Ok(Some(emblem));
    }
    if let Some(votes) = crate::grammar::vote::parse_additional_votes(stream) {
        return Ok(Some(votes));
    }

    if let Some(opening) = try_parse_opening_hand(stream)? {
        return Ok(Some(opening));
    }

    if let Some(w) = stream.peek_word() {
        let lower = w.to_lowercase();
        if lower == "when" || lower == "whenever" || lower == "at" {
            let cp_trig = stream.checkpoint();
            match parse_triggered_line(stream) {
                Ok(Some(ab)) => return Ok(Some(ab)),
                Err(e) => return Err(e),
                Ok(None) => stream.restore(cp_trig),
            }
        }
    }

    let cp_static = stream.checkpoint();
    match parse_static_line(stream) {
        Ok(Some(first)) => {
            let mut all = vec![first];
            while stream.has_more() {
                let cp_next = stream.checkpoint();
                let _ = stream.match_exact_token(&Token::Period);
                if let Some(special) = try_parse_special_action(stream)? {
                    all.push(special);
                    break;
                }
                stream.restore(cp_next);
                if matches!(
                    stream.peek_word().map(str::to_lowercase).as_deref(),
                    Some("when" | "whenever" | "at")
                ) {
                    match parse_triggered_line(stream) {
                        Ok(Some(ab)) => {
                            all.push(ab);
                            break;
                        }
                        _ => {
                            stream.restore(cp_next);
                            break;
                        }
                    }
                }
                match parse_static_line(stream) {
                    Ok(Some(next)) if stream.pos() > cp_next => all.push(next),
                    _ => {
                        stream.restore(cp_next);
                        break;
                    }
                }
            }
            return Ok(Some(if all.len() == 1 {
                all.remove(0)
            } else {
                AbilityAst::Multiple(all)
            }));
        }
        Err(e) => return Err(e),
        Ok(None) => stream.restore(cp_static),
    }

    let sentences = parse_sentences(stream)?;
    if sentences.is_empty() {
        Ok(None)
    } else {
        Ok(Some(AbilityAst::SpellEffect(sentences)))
    }
}

fn match_self_card_ref(stream: &mut TokenStream) -> bool {
    if stream.match_exact_token(&Token::SelfRef) {
        return true;
    }
    let cp = stream.checkpoint();
    if stream.match_word("this") && stream.peek_word().is_some() {
        stream.next();
        return true;
    }
    stream.restore(cp);
    false
}

fn try_parse_special_action(stream: &mut TokenStream) -> Result<Option<AbilityAst>, ParseError> {
    let cp = stream.checkpoint();

    if stream.match_word("you")
        && stream.match_word("may")
        && stream.match_word("discard")
        && match_self_card_ref(stream)
        && {
            let _ = stream.match_word("at");
            true
        }
        && stream.match_word("any")
        && stream.match_word("time")
        && stream.match_word("you")
        && stream.match_word("could")
        && stream.match_word("cast")
        && stream.match_word("an")
        && stream.match_word("instant")
    {
        let _ = stream.match_exact_token(&Token::Period);
        if !stream.has_more() {
            return Ok(Some(AbilityAst::SpecialAction(
                SpecialActionAst::DiscardSelf,
            )));
        }
    }
    stream.restore(cp);

    let any_player = stream.match_word("any") && stream.match_word("player");
    if (any_player || stream.match_word("you"))
        && stream.match_word("may")
        && stream.match_word("pay")
    {
        let cost = parse_costs_prefix(stream);
        let for_that_player = if stream.match_word("for") {
            if stream.match_word("that") {
                stream.match_word("player")
            } else {
                stream.match_word("you")
            }
        } else {
            false
        };
        if !cost.is_empty()
            && for_that_player
            && stream.match_word("to")
            && stream.match_word("ignore")
            && stream.match_word("this")
            && stream.match_word("effect")
            && stream.match_word("until")
            && stream.match_word("end")
            && stream.match_word("of")
            && stream.match_word("turn")
        {
            let _ = stream.match_exact_token(&Token::Period);
            if !stream.has_more() {
                return Ok(Some(AbilityAst::SpecialAction(
                    SpecialActionAst::IgnorePreviousStatic { cost, any_player },
                )));
            }
        }
    }
    stream.restore(cp);
    Ok(None)
}

fn parse_equip(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    let equip = stream.match_word("equip");
    if !equip && !stream.match_word("fortify") {
        return None;
    }
    let after_keyword = stream.checkpoint();
    for quality in [false, true] {
        stream.restore(after_keyword);
        let mut target = NounPhraseAst::target_creature_you_control();
        if !equip {
            target.head = HeadNounAst::Land;
        }
        if quality {
            let Ok(asked) = parse_noun_phrase(stream) else {
                continue;
            };
            if asked.determiner.is_some() {
                continue;
            }
            let of_players = target.qualifiers;
            target = asked;
            target.determiner = Some(DeterminerAst::Target);
            if matches!(
                target.head,
                HeadNounAst::Subtype(_) | HeadNounAst::Commander | HeadNounAst::CompoundOr(_)
            ) {
                target.adjectives.push(AdjectiveAst::CardType(
                    mtg_ir::card_type::CardType::Creature,
                ));
            }
            target.qualifiers.extend(of_players);
        }
        let _ = stream.match_exact_token(&Token::Minus);
        let Ok(costs) = parse_costs(stream) else {
            continue;
        };
        let _ = stream.match_exact_token(&Token::Period);
        if costs.is_empty() || stream.has_more() {
            continue;
        }
        return Some(AbilityAst::Activated {
            costs,
            effects: vec![SentenceAst {
                verbs: vec![VerbAst::Attach { target }],
                for_each: None,
                where_x: None,
            }],
            is_mana_ability: false,
            restrictions: vec![mtg_ir::ability::ActivationRestriction::SorcerySpeed],
            keyword: Some(if equip {
                mtg_ir::KeywordId::Equip
            } else {
                mtg_ir::KeywordId::Fortify
            }),
        });
    }
    stream.restore(start);
    None
}

fn parse_costs_prefix(stream: &mut TokenStream) -> Vec<CostAst> {
    let mut out = Vec::new();
    while let Some(Token::Mana(mc)) = stream.peek_token().cloned() {
        stream.next();
        out.push(CostAst::Mana(mc));
    }
    out
}

fn try_parse_opening_hand(stream: &mut TokenStream) -> Result<Option<AbilityAst>, ParseError> {
    let cp = stream.checkpoint();

    if stream.match_word("any")
        && stream.match_word("time")
        && stream.match_word("you")
        && stream.match_word("could")
        && stream.match_word("mulligan")
    {
        let _ = stream.match_exact_token(&Token::Comma);
        if stream.match_word("you") && stream.match_word("may") && stream.match_word("exile") {
            let matched_hand = if stream.match_word("your") && stream.match_word("hand") {
                true
            } else if stream.match_word("all") {
                let _ = stream.match_word("the");
                stream.match_word("cards")
                    && (stream.match_word("from") || stream.match_word("in"))
                    && stream.match_word("your")
                    && stream.match_word("hand")
            } else {
                false
            };
            if matched_hand {
                let _ = stream.match_exact_token(&Token::Comma);
                let _ = stream.match_word("and") || stream.match_word("then");
                if stream.match_word("draw")
                    && stream.match_word("that")
                    && stream.match_word("many")
                    && stream.match_word("cards")
                {
                    let _ = stream.match_exact_token(&Token::Period);
                    if !stream.has_more() {
                        return Ok(Some(AbilityAst::OpeningHand(
                            OpeningHandAst::MulliganExileAndDraw,
                        )));
                    }
                }
            }
        }
        stream.restore(cp);
    }

    if stream.match_word("if")
        && match_self_card_ref(stream)
        && stream.match_word("is")
        && stream.match_word("in")
        && stream.match_word("your")
        && stream.match_word("opening")
        && stream.match_word("hand")
    {
        let _ = stream.match_exact_token(&Token::Comma);
        if stream.match_word("you")
            && stream.match_word("may")
            && stream.match_word("begin")
            && stream.match_word("the")
            && stream.match_word("game")
            && stream.match_word("with")
            && stream.match_word("it")
            && stream.match_word("on")
            && stream.match_word("the")
            && stream.match_word("battlefield")
        {
            let _ = stream.match_exact_token(&Token::Period);
            if !stream.has_more() {
                return Ok(Some(AbilityAst::OpeningHand(
                    OpeningHandAst::BeginOnBattlefield,
                )));
            }
        }
        stream.restore(cp);
    }

    if stream.match_word("you")
        && stream.match_word("may")
        && stream.match_word("reveal")
        && match_self_card_ref(stream)
        && stream.match_word("from")
        && stream.match_word("your")
        && stream.match_word("opening")
        && stream.match_word("hand")
    {
        let _ = stream.match_exact_token(&Token::Period);
        if stream.match_word("if") && stream.match_word("you") && stream.match_word("do") {
            let _ = stream.match_exact_token(&Token::Comma);
            let cp_upkeep = stream.checkpoint();
            if stream.match_word("at")
                && stream.match_word("the")
                && stream.match_word("beginning")
                && stream.match_word("of")
                && stream.match_word("the")
                && stream.match_word("first")
                && stream.match_word("upkeep")
            {
                let _ = stream.match_exact_token(&Token::Comma);
            } else {
                stream.restore(cp_upkeep);
            }
            let effects = parse_sentences(stream)?;
            if !effects.is_empty() && !stream.has_more() {
                return Ok(Some(AbilityAst::OpeningHand(OpeningHandAst::Reveal {
                    effects,
                })));
            }
        }
        stream.restore(cp);
    }

    stream.restore(cp);
    Ok(None)
}

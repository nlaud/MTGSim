//! Parser for full sentences, clauses, and lines.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::cost::parse_costs;
use crate::grammar::noun_phrase::{parse_counter_kind, parse_noun_phrase, parse_value_expression};
use crate::grammar::stream::TokenStream;
use crate::grammar::verb::{
    parse_copy_exceptions, parse_grants, parse_verb_clause, parse_verb_clause_for, verb_subject,
};
use crate::registry::{is_deckbuilding_keyword, parse_keyword};
use crate::tokenize::Token;
use mtg_ir::replacement::{AsEntersChoice, DrawReplacementAction};
use mtg_ir::zone::ZoneKind;

/// Checks if a line is a pure keyword line (e.g. "Flying", "First strike, vigilance").
/// Keeps every keyword on the line.
pub fn try_parse_keyword_line(stream: &mut TokenStream) -> Option<Vec<mtg_ir::keyword::KeywordId>> {
    let cp = stream.checkpoint();
    let mut keywords = Vec::new();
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
        if stream.peek_token() == Some(&Token::Comma) {
            stream.next();
            continue;
        }

        // Try single-word or multi-word keywords (e.g. "first strike", "double strike")
        let mut matched = false;
        if let Some(w1) = stream.peek_word() {
            let w1_lower = w1.to_lowercase();
            if let Some(w2_tok) = stream.peek_at(1) {
                if let Token::Word(w2) = &w2_tok.token {
                    let combined = format!("{} {}", w1_lower, w2.to_lowercase());
                    if let Some(kw) = parse_keyword(&combined) {
                        keywords.push(kw);
                        stream.next();
                        stream.next();
                        matched = true;
                    } else if is_deckbuilding_keyword(&combined) {
                        stream.next();
                        stream.next();
                        matched = true;
                    }
                }
            }
            if !matched {
                if let Some(kw) = parse_keyword(&w1_lower) {
                    keywords.push(kw);
                    stream.next();
                    matched = true;
                } else if is_deckbuilding_keyword(&w1_lower) {
                    stream.next();
                    matched = true;
                }
            }
        }

        if !matched {
            stream.restore(cp);
            return None;
        }
        matched_any = true;
    }

    if keywords.is_empty() && !matched_any {
        stream.restore(cp);
        None
    } else {
        Some(keywords)
    }
}

fn parse_roman_numeral(word: &str) -> Option<u32> {
    match word.to_uppercase().as_str() {
        "I" => Some(1),
        "II" => Some(2),
        "III" => Some(3),
        "IV" => Some(4),
        "V" => Some(5),
        "VI" => Some(6),
        "VII" => Some(7),
        _ => None,
    }
}

/// The ability "Crew N" stands for.
pub fn crew_ability(n: u32) -> AbilityAst {
    AbilityAst::Activated {
        costs: vec![CostAst::Crew(n)],
        effects: vec![SentenceAst {
            verbs: vec![VerbAst::BecomesArtifactCreatureUntilEndOfTurn],
            for_each: None,
            where_x: None,
        }],
        is_mana_ability: false,
        restrictions: Vec::new(),
    }
}

/// Parses the text of an ability that sits inside quotes (or is spelled out by a rule, like the
/// ability of a Treasure token). The whole text must become one ability.
pub fn parse_embedded_ability(text: &str) -> Result<AbilityAst, ParseError> {
    let text = text.trim().trim_end_matches(',').trim();
    let tokens = crate::tokenize::tokenize(text);
    let mut stream = TokenStream::new(&tokens, text);
    let mut additional = Vec::new();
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

/// Parses an oracle text line into an `AbilityAst`.
/// A pure keyword line goes through `try_parse_keyword_line` first, which keeps every keyword.
pub fn parse_line(
    stream: &mut TokenStream,
    additional_costs: &mut Vec<CostAst>,
) -> Result<Option<AbilityAst>, ParseError> {
    if !stream.has_more() {
        return Ok(None);
    }

    // 1. Check for "As an additional cost to cast ~,"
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
        // Cost clause, e.g. "sacrifice a creature"
        let costs = parse_costs(stream)?;
        additional_costs.extend(costs);
        let _ = stream.match_exact_token(&Token::Period);
        if !stream.has_more() {
            return Ok(None);
        }
    } else {
        stream.restore(cp_add_cost);
    }

    // Check for "Enchant <filter>"
    let cp_enchant = stream.checkpoint();
    if stream.match_word("enchant") {
        if let Ok(np) = parse_noun_phrase(stream) {
            let _ = stream.match_exact_token(&Token::Period);
            if !stream.has_more() {
                return Ok(Some(AbilityAst::Enchant(np)));
            }
        }
        stream.restore(cp_enchant);
    }

    // Check for "Equip <cost>" or "Equip <target> <cost>"
    let cp_equip = stream.checkpoint();
    if stream.match_word("equip") {
        let cp_cost_first = stream.checkpoint();
        if let Ok(costs) = parse_costs(stream) {
            if !costs.is_empty() {
                let _ = stream.match_exact_token(&Token::Period);
                if !stream.has_more() {
                    let target = NounPhraseAst::target_creature_you_control();
                    return Ok(Some(AbilityAst::Activated {
                        costs,
                        effects: vec![SentenceAst {
                            verbs: vec![VerbAst::Attach { target }],
                            for_each: None,
                            where_x: None,
                        }],
                        is_mana_ability: false,
                        restrictions: vec![mtg_ir::ability::ActivationRestriction::SorcerySpeed],
                    }));
                }
            }
        }
        stream.restore(cp_cost_first);
        if let Ok(np) = parse_noun_phrase(stream) {
            if let Ok(costs) = parse_costs(stream) {
                if !costs.is_empty() {
                    let _ = stream.match_exact_token(&Token::Period);
                    if !stream.has_more() {
                        return Ok(Some(AbilityAst::Activated {
                            costs,
                            effects: vec![SentenceAst {
                                verbs: vec![VerbAst::Attach { target: np }],
                                for_each: None,
                                where_x: None,
                            }],
                            is_mana_ability: false,
                            restrictions: vec![
                                mtg_ir::ability::ActivationRestriction::SorcerySpeed,
                            ],
                        }));
                    }
                }
            }
        }
        stream.restore(cp_equip);
    }

    // Check for "Crew <N>"
    let cp_crew = stream.checkpoint();
    if stream.match_word("crew") {
        let n_opt = match stream.peek_token() {
            Some(Token::Number(n)) => Some(*n as u32),
            Some(Token::Word(w)) => w.parse::<u32>().ok(),
            _ => None,
        };
        if let Some(n) = n_opt {
            stream.next();
            let _ = stream.match_exact_token(&Token::Period);
            if !stream.has_more() {
                return Ok(Some(crew_ability(n)));
            }
        }
        stream.restore(cp_crew);
    }

    // Check for "Ward <cost>"
    let cp_ward = stream.checkpoint();
    if stream.match_word("ward") {
        let _ = stream.match_exact_token(&Token::Minus);
        if let Ok(costs) = parse_costs(stream) {
            let _ = stream.match_exact_token(&Token::Period);
            if !stream.has_more() {
                return Ok(Some(AbilityAst::Ward(costs)));
            }
        }
        stream.restore(cp_ward);
    }

    // Check for "Kicker <cost>"
    let cp_kicker = stream.checkpoint();
    if stream.match_word("kicker") {
        if let Some(Token::Mana(mc)) = stream.peek_token() {
            let cost = mc.clone();
            stream.next();
            let _ = stream.match_exact_token(&Token::Period);
            additional_costs.push(CostAst::Kicker(cost));
            if !stream.has_more() {
                return Ok(None);
            }
        } else {
            stream.restore(cp_kicker);
        }
    }

    // Check for "Flashback <cost>"
    let cp_flashback = stream.checkpoint();
    if stream.match_word("flashback") {
        if let Some(Token::Mana(mc)) = stream.peek_token() {
            let cost = mc.clone();
            stream.next();
            let _ = stream.match_exact_token(&Token::Period);
            additional_costs.push(CostAst::Flashback(cost));
            if !stream.has_more() {
                return Ok(None);
            }
        } else {
            stream.restore(cp_flashback);
        }
    }

    // Check for "You may pay <cost> rather than pay this spell's mana cost"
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
                // "~'s mana cost": nothing else may follow.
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

    // Check for Saga Chapter lines: "I, II - <effect>"
    let cp_saga = stream.checkpoint();
    let mut chapters = Vec::new();
    while let Some(w) = stream.peek_word() {
        if let Some(ch) = parse_roman_numeral(w) {
            stream.next();
            chapters.push(ch);
            let _ = stream.match_exact_token(&Token::Comma) || stream.match_word("and");
        } else {
            break;
        }
    }
    if !chapters.is_empty()
        && (stream.match_exact_token(&Token::Minus)
            || stream.match_exact_token(&Token::Colon)
            || stream.match_exact_token(&Token::Comma)
            || stream.match_word("-"))
    {
        let sentences = parse_sentences(stream)?;
        let abilities: Vec<AbilityAst> = chapters
            .into_iter()
            .map(|ch| {
                AbilityAst::Triggered(TriggeredAbilityAst {
                    trigger: TriggerAst::When(EventPatternAst::SagaChapter {
                        saga: NounPhraseAst::self_ref(),
                        chapter: Some(ch),
                    }),
                    intervening_if: None,
                    limit: None,
                    optional: false,
                    effects: sentences.clone(),
                })
            })
            .collect();
        if abilities.len() == 1 {
            return Ok(Some(abilities.into_iter().next().unwrap()));
        } else {
            return Ok(Some(AbilityAst::Multiple(abilities)));
        }
    } else {
        stream.restore(cp_saga);
    }

    // 2. Check for activated ability containing colon ':'
    // Scan ahead for ':' before any period
    let mut has_colon = false;
    let mut peek_idx = 0;
    while let Some(tok) = stream.peek_at(peek_idx) {
        if tok.token == Token::Colon {
            has_colon = true;
            break;
        }
        if tok.token == Token::Period {
            break;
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
            if skip_regeneration_rider(stream) {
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
        }));
    }

    // 3. Check for triggered ability: starts with "When", "Whenever", or "At"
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

    // 4. Check for static ability
    let cp_static = stream.checkpoint();
    match parse_static_line(stream) {
        Ok(Some(first)) => {
            // Several static sentences can share a line: "~ enters with ... If X is 2 or less,
            // it enters tapped."
            let mut all = vec![first];
            while stream.has_more() {
                let cp_next = stream.checkpoint();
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

    // 5. Regular spell effect sentence(s)
    let sentences = parse_sentences(stream)?;
    if sentences.is_empty() {
        Ok(None)
    } else {
        Ok(Some(AbilityAst::SpellEffect(sentences)))
    }
}

/// Reads what follows "enters with": "a +1/+1 counter on it", "two shield counters",
/// "a +1/+1 counter on it for each other spell cast this turn",
/// "a number of stun counters equal to three minus X".
fn parse_enters_counters(
    stream: &mut TokenStream,
) -> Result<(mtg_ir::obj_ref::CounterKind, ValueAst), ParseError> {
    let cp_start = stream.checkpoint();
    if stream.match_word("a") && stream.match_word("number") && stream.match_word("of") {
        let Some(counter) = parse_counter_kind(stream) else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        };
        if !(stream.match_word("counters") || stream.match_word("counter")) {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        if stream.match_word("on")
            && !(stream.match_word("it") || stream.match_exact_token(&Token::SelfRef))
        {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        if !(stream.match_word("equal") && stream.match_word("to")) {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        let value = parse_value_expression(stream)?;
        return Ok((counter, value));
    }
    stream.restore(cp_start);
    let base = parse_value_expression(stream)?;
    let Some(counter) = parse_counter_kind(stream) else {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    };
    if !(stream.match_word("counters") || stream.match_word("counter")) {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    if stream.match_word("on")
        && !(stream.match_word("it") || stream.match_exact_token(&Token::SelfRef))
    {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    let cp_each = stream.checkpoint();
    if stream.match_word("for") && stream.match_word("each") {
        let per = parse_for_each_value(stream)?;
        let count = if base == ValueAst::Fixed(1) {
            per
        } else {
            ValueAst::Product(Box::new(base), Box::new(per))
        };
        return Ok((counter, count));
    }
    stream.restore(cp_each);
    Ok((counter, base))
}

/// Reads what follows "for each": a noun phrase, or "other spell cast this turn".
pub fn parse_for_each_value(stream: &mut TokenStream) -> Result<ValueAst, ParseError> {
    let cp = stream.checkpoint();
    if stream.match_word("other")
        && stream.match_word("spell")
        && stream.match_word("cast")
        && stream.match_word("this")
        && stream.match_word("turn")
    {
        return Ok(ValueAst::SpellsCastThisTurn);
    }
    stream.restore(cp);
    Ok(ValueAst::Count(Box::new(parse_noun_phrase(stream)?)))
}

pub fn parse_static_line(stream: &mut TokenStream) -> Result<Option<AbilityAst>, ParseError> {
    if !stream.has_more() {
        return Ok(None);
    }

    let cp_start = stream.checkpoint();

    // Check if the stream contains "until end of turn"
    // If it contains "until end", this is not a static ability
    let mut peek_idx = 0;
    while let Some(tok) = stream.peek_at(peek_idx) {
        if let Token::Word(w) = &tok.token {
            if w.eq_ignore_ascii_case("until") {
                if let Some(tok2) = stream.peek_at(peek_idx + 1) {
                    if let Token::Word(w2) = &tok2.token {
                        if w2.eq_ignore_ascii_case("end") {
                            return Ok(None);
                        }
                    }
                }
            }
        }
        peek_idx += 1;
    }

    // Check CDA: "~'s power and toughness are each equal to <value>."
    let cp_cda = stream.checkpoint();
    if stream.match_exact_token(&Token::SelfRef) || stream.match_word("this") {
        let _ = stream.match_word("'s")
            || (stream.match_exact_token(&Token::Symbol('\'')) && stream.match_word("s"))
            || stream.match_word("s");
        if stream.match_word("power")
            && stream.match_word("and")
            && stream.match_word("toughness")
            && stream.match_word("are")
        {
            let _ = stream.match_word("each");
            if stream.match_word("equal") && stream.match_word("to") {
                let val = parse_value_expression(stream)?;
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: vec![ContinuousModificationAst::SetPtCda {
                        power: val.clone(),
                        toughness: val,
                    }],
                    condition: None,
                    replacement: None,
                })));
            }
        }
    }
    stream.restore(cp_cda);

    // 1. "Damage can't be prevented."
    let cp_dcbp = stream.checkpoint();
    if stream.match_word("damage")
        && (stream.match_word("can't") || stream.match_word("cannot"))
        && stream.match_word("be")
        && stream.match_word("prevented")
    {
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst::self_ref(),
            modifications: Vec::new(),
            condition: None,
            replacement: Some(ReplacementEffectAst {
                is_self: false,
                condition: None,
                kind: ReplacementKindAst::DamageCantBePrevented,
            }),
        })));
    }
    stream.restore(cp_dcbp);

    // 2. "As ~ enters [the battlefield], choose <a color / an opponent / a card type>."
    let cp_as = stream.checkpoint();
    if stream.match_word("as")
        && (stream.match_exact_token(&Token::SelfRef) || stream.match_word("this"))
        && stream.match_word("enters")
    {
        if stream.match_word("the") {
            let _ = stream.match_word("battlefield");
        }
        let _ = stream.match_exact_token(&Token::Comma);
        let cp_choice = stream.checkpoint();
        if stream.match_word("choose") {
            let choice = if stream.match_word("a") && stream.match_word("color") {
                Some(AsEntersChoice::Color)
            } else if stream.match_word("an") && stream.match_word("opponent") {
                Some(AsEntersChoice::Opponent)
            } else if (stream.match_word("a") || stream.match_word("any"))
                && (stream.match_word("card") || stream.match_word("creature"))
                && stream.match_word("type")
            {
                Some(AsEntersChoice::CardType)
            } else {
                None
            };
            if let Some(c) = choice {
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffectAst {
                        is_self: true,
                        condition: None,
                        kind: ReplacementKindAst::AsEntersChoose { choice: c },
                    }),
                })));
            } else {
                stream.restore(cp_choice);
                return Err(ParseError::Unparsed(stream.remaining_span()));
            }
        }
    }
    stream.restore(cp_as);

    // 2b. "You may have ~ enter [the battlefield] as a copy of [filter] [except ...]."
    let cp_clone = stream.checkpoint();
    let _ = stream.match_word("you");
    if stream.match_word("may")
        && stream.match_word("have")
        && (stream.match_exact_token(&Token::SelfRef) || stream.match_word("this"))
        && stream.match_word("enter")
    {
        if stream.match_word("the") {
            let _ = stream.match_word("battlefield");
        }
        if stream.match_word("as")
            && stream.match_word("a")
            && stream.match_word("copy")
            && stream.match_word("of")
        {
            let _ = stream.match_word("any");
            let filter = Some(parse_noun_phrase(stream)?);
            // The only choice a clone has is among permanents on the battlefield.
            let cp_bf = stream.checkpoint();
            if !(stream.match_word("on")
                && stream.match_word("the")
                && stream.match_word("battlefield"))
            {
                stream.restore(cp_bf);
            }
            let exceptions = parse_copy_exceptions(stream)?;
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffectAst {
                    is_self: true,
                    condition: None,
                    kind: ReplacementKindAst::EntersAsCopy { filter, exceptions },
                }),
            })));
        }
    }
    stream.restore(cp_clone);

    // 3. "If ... would ..., ... instead."
    let cp_if = stream.checkpoint();
    if stream.match_word("if") {
        if stream.match_word("a")
            && stream.match_word("card")
            && stream.match_word("would")
            && stream.match_word("be")
            && stream.match_word("put")
            && stream.match_word("into")
            && (stream.match_word("a") || stream.match_word("any"))
            && stream.match_word("graveyard")
            && stream.match_word("from")
            && stream.match_word("anywhere")
        {
            let _ = stream.match_exact_token(&Token::Comma);
            if stream.match_word("exile") && stream.match_word("it") && stream.match_word("instead")
            {
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffectAst {
                        is_self: false,
                        condition: None,
                        kind: ReplacementKindAst::ZoneChange {
                            filter: None,
                            from: None,
                            to: ZoneKind::Graveyard,
                            replacement_to: ZoneKind::Exile,
                        },
                    }),
                })));
            }
        }
        stream.restore(cp_if);
        let cp_if2 = stream.checkpoint();
        stream.match_word("if");

        let is_one = stream.match_word("one") || stream.match_exact_token(&Token::Number(1));
        if is_one
            && stream.match_word("or")
            && stream.match_word("more")
            && stream.match_word("tokens")
            && stream.match_word("would")
            && stream.match_word("be")
            && stream.match_word("created")
        {
            let _ = stream.match_exact_token(&Token::Comma);
            if (stream.match_word("twice") || stream.match_word("double"))
                && stream.match_word("that")
                && stream.match_word("many")
                && stream.match_word("tokens")
                && (stream.match_word("are")
                    || (stream.match_word("would") && stream.match_word("be")))
                && stream.match_word("created")
                && stream.match_word("instead")
            {
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffectAst {
                        is_self: false,
                        condition: None,
                        kind: ReplacementKindAst::TokenCreation {
                            player: SubjectAst::You,
                            multiplier: 2,
                        },
                    }),
                })));
            }
        }
        stream.restore(cp_if2);
        let cp_if3 = stream.checkpoint();
        stream.match_word("if");

        if stream.match_word("you")
            && stream.match_word("would")
            && stream.match_word("draw")
            && (stream.match_word("a") || stream.match_word("one"))
            && stream.match_word("card")
        {
            let mut step = None;
            if stream.match_word("during")
                && stream.match_word("your")
                && stream.match_word("draw")
                && stream.match_word("step")
            {
                step = Some(mtg_ir::trigger::StepPattern::BeginningOfDraw);
            }
            let _ = stream.match_exact_token(&Token::Comma);
            if stream.match_word("skip")
                && stream.match_word("that")
                && stream.match_word("draw")
                && stream.match_word("instead")
            {
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffectAst {
                        is_self: false,
                        condition: None,
                        kind: ReplacementKindAst::Draw {
                            player: SubjectAst::You,
                            step,
                            action: DrawReplacementAction::Skip,
                        },
                    }),
                })));
            } else if stream.match_word("exile")
                && stream.match_word("the")
                && stream.match_word("top")
                && stream.match_word("card")
                && stream.match_word("of")
                && stream.match_word("your")
                && stream.match_word("library")
                && stream.match_word("instead")
            {
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffectAst {
                        is_self: false,
                        condition: None,
                        kind: ReplacementKindAst::Draw {
                            player: SubjectAst::You,
                            step,
                            action: DrawReplacementAction::ExileTopCard,
                        },
                    }),
                })));
            }
        }
        stream.restore(cp_if3);
        let cp_if4 = stream.checkpoint();
        stream.match_word("if");

        if stream.match_word("you")
            && stream.match_word("would")
            && stream.match_word("gain")
            && stream.match_word("life")
        {
            let _ = stream.match_exact_token(&Token::Comma);
            if stream.match_word("you")
                && stream.match_word("gain")
                && stream.match_word("that")
                && stream.match_word("much")
                && stream.match_word("life")
            {
                if stream.match_word("plus") {
                    let val = parse_value_expression(stream)?;
                    if stream.match_word("instead") {
                        let _ = stream.match_exact_token(&Token::Period);
                        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                            filter: NounPhraseAst::self_ref(),
                            modifications: Vec::new(),
                            condition: None,
                            replacement: Some(ReplacementEffectAst {
                                is_self: false,
                                condition: None,
                                kind: ReplacementKindAst::LifeGain {
                                    player: SubjectAst::You,
                                    modification: LifeGainModificationAst::Add(val),
                                },
                            }),
                        })));
                    }
                }
            }
        }
        stream.restore(cp_if4);
        let cp_if5 = stream.checkpoint();
        stream.match_word("if");

        if stream.match_word("a")
            && stream.match_word("source")
            && stream.match_word("would")
            && stream.match_word("deal")
            && stream.match_word("damage")
            && stream.match_word("to")
        {
            if stream.match_exact_token(&Token::SelfRef) || stream.match_word("this") {
                let _ = stream.match_exact_token(&Token::Comma);
                if (stream.match_word("it")
                    || (stream.match_word("that") && stream.match_word("source")))
                    && stream.match_word("deals")
                    && (stream.match_word("double") || stream.match_word("twice"))
                    && stream.match_word("that")
                    && stream.match_word("damage")
                    && stream.match_word("instead")
                {
                    let _ = stream.match_exact_token(&Token::Period);
                    return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                        filter: NounPhraseAst::self_ref(),
                        modifications: Vec::new(),
                        condition: None,
                        replacement: Some(ReplacementEffectAst {
                            is_self: true,
                            condition: None,
                            kind: ReplacementKindAst::Damage {
                                source_filter: None,
                                target_filter: None,
                                is_combat: None,
                                modification: DamageModificationAst::Double,
                            },
                        }),
                    })));
                }
            }
        }
        stream.restore(cp_if5);
        let cp_if6 = stream.checkpoint();
        stream.match_word("if");

        // "If ~ would die, exile it instead."
        if stream.match_exact_token(&Token::SelfRef) || stream.match_word("this") {
            if stream.match_word("would") && stream.match_word("die") {
                let _ = stream.match_exact_token(&Token::Comma);
                if stream.match_word("exile")
                    && stream.match_word("it")
                    && stream.match_word("instead")
                {
                    let _ = stream.match_exact_token(&Token::Period);
                    return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                        filter: NounPhraseAst::self_ref(),
                        modifications: Vec::new(),
                        condition: None,
                        replacement: Some(ReplacementEffectAst {
                            is_self: true,
                            condition: None,
                            kind: ReplacementKindAst::ZoneChange {
                                filter: None,
                                from: Some(ZoneKind::Battlefield),
                                to: ZoneKind::Graveyard,
                                replacement_to: ZoneKind::Exile,
                            },
                        }),
                    })));
                }
            }
        }
        stream.restore(cp_if6);
        let cp_if7 = stream.checkpoint();
        stream.match_word("if");

        // "If a creature would die, exile it instead."
        if let Ok(np) = parse_noun_phrase(stream) {
            if stream.match_word("would") && stream.match_word("die") {
                let _ = stream.match_exact_token(&Token::Comma);
                if stream.match_word("exile")
                    && (stream.match_word("it")
                        || stream.match_word("that")
                        || stream.match_word("them"))
                    && stream.match_word("instead")
                {
                    let _ = stream.match_exact_token(&Token::Period);
                    return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                        filter: NounPhraseAst::self_ref(),
                        modifications: Vec::new(),
                        condition: None,
                        replacement: Some(ReplacementEffectAst {
                            is_self: false,
                            condition: None,
                            kind: ReplacementKindAst::ZoneChange {
                                filter: Some(np),
                                from: Some(ZoneKind::Battlefield),
                                to: ZoneKind::Graveyard,
                                replacement_to: ZoneKind::Exile,
                            },
                        }),
                    })));
                }
            }
        }
        stream.restore(cp_if7);
    }
    stream.restore(cp_if);

    // 3b. "If X is 2 or less, it enters tapped."
    let cp_cond_tapped = stream.checkpoint();
    if stream.match_word("if") && stream.match_exact_token(&Token::Variable('X')) {
        if stream.match_word("is") {
            if let Ok(value) = crate::grammar::noun_phrase::parse_value(stream) {
                let cmp = if stream.match_word("or") {
                    if stream.match_word("less") || stream.match_word("fewer") {
                        Some(mtg_ir::obj_ref::Cmp::LessOrEqual)
                    } else if stream.match_word("more") || stream.match_word("greater") {
                        Some(mtg_ir::obj_ref::Cmp::GreaterOrEqual)
                    } else {
                        None
                    }
                } else {
                    Some(mtg_ir::obj_ref::Cmp::Equal)
                };
                if let Some(cmp) = cmp {
                    let _ = stream.match_exact_token(&Token::Comma);
                    if (stream.match_word("it") || stream.match_exact_token(&Token::SelfRef))
                        && stream.match_word("enters")
                        && stream.match_word("tapped")
                    {
                        let _ = stream.match_exact_token(&Token::Period);
                        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                            filter: NounPhraseAst::self_ref(),
                            modifications: Vec::new(),
                            condition: None,
                            replacement: Some(ReplacementEffectAst {
                                is_self: true,
                                condition: Some(ConditionAst::Compare {
                                    lhs: ValueAst::Variable('X'),
                                    cmp,
                                    rhs: value,
                                }),
                                kind: ReplacementKindAst::EntersTapped { filter: None },
                            }),
                        })));
                    }
                }
            }
        }
    }
    stream.restore(cp_cond_tapped);

    // 4. "~ enters the battlefield tapped." / "~ enters tapped."
    let cp_et = stream.checkpoint();
    if stream.match_exact_token(&Token::SelfRef) || stream.match_word("this") {
        if stream.match_word("enters") {
            if stream.match_word("the") {
                let _ = stream.match_word("battlefield");
            }
            if stream.match_word("tapped") {
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffectAst {
                        is_self: true,
                        condition: None,
                        kind: ReplacementKindAst::EntersTapped { filter: None },
                    }),
                })));
            } else if stream.match_word("with") {
                let (counter, count) = parse_enters_counters(stream)?;
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffectAst {
                        is_self: true,
                        condition: None,
                        kind: ReplacementKindAst::EntersWithCounters {
                            filter: None,
                            counter,
                            count,
                        },
                    }),
                })));
            }
        }
    }
    stream.restore(cp_et);

    // 5. "<filter> enters/enter [the battlefield] tapped."
    let cp_other_et = stream.checkpoint();
    if let Ok(np) = parse_noun_phrase(stream) {
        if stream.match_word("enters") || stream.match_word("enter") {
            if stream.match_word("the") {
                let _ = stream.match_word("battlefield");
            }
            if stream.match_word("tapped") {
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffectAst {
                        is_self: false,
                        condition: None,
                        kind: ReplacementKindAst::EntersTapped { filter: Some(np) },
                    }),
                })));
            }
        }
    }
    stream.restore(cp_other_et);

    // Check for "You control <noun phrase>" (static ability)
    let cp_you_ctrl = stream.checkpoint();
    if stream.match_word("you") && stream.match_word("control") {
        if let Ok(np) = parse_noun_phrase(stream) {
            let _ = stream.match_exact_token(&Token::Period);
            if !stream.has_more() {
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: np,
                    modifications: vec![ContinuousModificationAst::ChangeController(0)],
                    condition: None,
                    replacement: None,
                })));
            }
        }
        stream.restore(cp_you_ctrl);
    }

    // Try parsing the subject noun phrase
    let cp_subj = stream.checkpoint();
    let subject = match parse_noun_phrase(stream) {
        Ok(np) => np,
        Err(_) => {
            stream.restore(cp_subj);
            return Ok(None);
        }
    };
    if crate::lower::is_targeted(&subject) {
        stream.restore(cp_start);
        return Ok(None);
    }

    let mut modifications = Vec::new();
    let mut condition = None;

    // One or more clauses about the subject, joined by commas and "and".
    loop {
        if !parse_static_clause(stream, &mut modifications, &mut condition)? {
            break;
        }
        let cp_join = stream.checkpoint();
        let comma = stream.match_exact_token(&Token::Comma);
        let and = stream.match_word("and");
        if !(comma || and) || !static_clause_ahead(stream)? {
            stream.restore(cp_join);
            break;
        }
    }
    if modifications.is_empty() {
        stream.restore(cp_start);
        return Ok(None);
    }
    // "Creatures can't be blocked this turn" is a one-turn effect of a spell, not a static ability.
    if stream.peek_word() == Some("this")
        && matches!(stream.peek_at(1).map(|t| &t.token), Some(Token::Word(w)) if w == "turn")
    {
        stream.restore(cp_start);
        return Ok(None);
    }

    // Optional condition: "as long as <condition>"
    let cp_cond = stream.checkpoint();
    if stream.match_word("as") && stream.match_word("long") && stream.match_word("as") {
        match parse_condition(stream) {
            Ok(c) if condition.is_none() => condition = Some(c),
            _ => {
                stream.restore(cp_start);
                return Ok(None);
            }
        }
    } else {
        stream.restore(cp_cond);
        // "costs {2} less to cast if you control a Vehicle"
        let is_cost = modifications.iter().all(|m| {
            matches!(
                m,
                ContinuousModificationAst::CostReduction(_)
                    | ContinuousModificationAst::CostIncrease(_)
            )
        });
        if is_cost && stream.match_word("if") {
            match parse_condition(stream) {
                Ok(c) if condition.is_none() => condition = Some(c),
                _ => {
                    stream.restore(cp_start);
                    return Ok(None);
                }
            }
        }
    }

    let _ = stream.match_exact_token(&Token::Period);

    Ok(Some(AbilityAst::Static(StaticAbilityAst {
        filter: subject,
        modifications,
        condition,
        replacement: None,
    })))
}

/// Reads what follows "is": "an Angel in addition to its other types", "an artifact in addition
/// to its other types", or "a blue Frog creature with base power and toughness 1/1". The first
/// adds to the object, the second sets what it is (rules 205.1a, 205.1b, 613.1d to 613.1e).
pub(crate) fn parse_type_change(
    stream: &mut TokenStream,
) -> Result<Option<Vec<ContinuousModificationAst>>, ParseError> {
    let cp = stream.checkpoint();
    if !(stream.match_word("a") || stream.match_word("an")) {
        return Ok(None);
    }
    let mut colors = Vec::new();
    let mut types = Vec::new();
    let mut subtypes: Vec<String> = Vec::new();
    while let Some(word) = stream.peek_word() {
        let lower = word.to_lowercase();
        if matches!(lower.as_str(), "with" | "in") {
            break;
        }
        if let Some(c) = crate::registry::parse_color(&lower) {
            colors.push(c);
        } else if let Some(t) = crate::registry::parse_card_type(&lower) {
            types.push(t);
        } else if let Some(st) = crate::registry::lookup_subtype(&lower) {
            subtypes.push(st);
        } else if stream
            .peek_source()
            .is_some_and(|w| w.starts_with(|c: char| c.is_uppercase()))
        {
            // A creature type no loaded card has yet is written with a capital.
            let mut chars = lower.chars();
            let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
            subtypes.push(first.unwrap_or_default() + chars.as_str());
        } else {
            break;
        }
        stream.next();
    }
    if colors.is_empty() && types.is_empty() && subtypes.is_empty() {
        stream.restore(cp);
        return Ok(None);
    }
    let mut mods = Vec::new();
    let additive = stream.match_word("in")
        && stream.match_word("addition")
        && stream.match_word("to")
        && (stream.match_word("its") || stream.match_word("their"))
        && stream.match_word("other")
        && stream.match_word("types");
    if additive {
        mods.extend(colors.into_iter().map(ContinuousModificationAst::AddColor));
        mods.extend(types.into_iter().map(ContinuousModificationAst::AddType));
        mods.extend(
            subtypes
                .into_iter()
                .map(ContinuousModificationAst::AddSubtype),
        );
        return Ok(Some(mods));
    }
    // Setting what an object is needs a card type, so that the old ones are replaced.
    if types.is_empty() {
        stream.restore(cp);
        return Ok(None);
    }
    if !colors.is_empty() {
        mods.push(ContinuousModificationAst::SetColors(colors));
    }
    for (i, t) in types.into_iter().enumerate() {
        mods.push(if i == 0 {
            ContinuousModificationAst::SetType(t)
        } else {
            ContinuousModificationAst::AddType(t)
        });
    }
    // Setting the card type drops the old creature types too.
    for (i, st) in subtypes.into_iter().enumerate() {
        mods.push(if i == 0 {
            ContinuousModificationAst::SetSubtype(st)
        } else {
            ContinuousModificationAst::AddSubtype(st)
        });
    }
    if stream.match_word("with") {
        let pt = stream.match_word("base")
            && stream.match_word("power")
            && stream.match_word("and")
            && stream.match_word("toughness");
        let Some(Token::Pt(p, t)) = stream.peek_token().cloned() else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        };
        if !pt {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        stream.next();
        mods.push(ContinuousModificationAst::SetPt {
            power: ValueAst::Fixed(i64::from(p)),
            toughness: ValueAst::Fixed(i64::from(t)),
        });
    }
    Ok(Some(mods))
}

/// Whether a double quote opens before the end of the sentence.
fn quote_ahead(stream: &TokenStream) -> bool {
    let mut offset = 0;
    while let Some(tok) = stream.peek_at(offset) {
        match tok.token {
            Token::Symbol('"') => return true,
            Token::Period => return false,
            _ => offset += 1,
        }
    }
    false
}

/// Whether another clause about the subject of a static ability starts here.
fn static_clause_ahead(stream: &mut TokenStream) -> Result<bool, ParseError> {
    let cp = stream.checkpoint();
    let mut mods = Vec::new();
    let mut cond = None;
    let found = parse_static_clause(stream, &mut mods, &mut cond);
    stream.restore(cp);
    found
}

/// Parses one clause about the subject of a static ability ("gets +1/+1 for each Bear you
/// control", "has flying", "can't attack unless you control a 1/1 creature", "is every creature
/// type"). Returns false, with the stream unmoved, when no clause starts here.
fn parse_static_clause(
    stream: &mut TokenStream,
    modifications: &mut Vec<ContinuousModificationAst>,
    condition: &mut Option<ConditionAst>,
) -> Result<bool, ParseError> {
    let cp = stream.checkpoint();

    // "can't" / "cannot"
    if stream.match_word("can't") || stream.match_word("cannot") {
        if stream.match_word("attack") {
            if (stream.match_word("or") || stream.match_word("and")) && stream.match_word("block") {
                modifications.push(ContinuousModificationAst::CantAttack);
                modifications.push(ContinuousModificationAst::CantBlock);
            } else {
                modifications.push(ContinuousModificationAst::CantAttack);
            }
            if stream.match_word("unless") {
                let cond = parse_condition(stream)?;
                if condition.is_some() {
                    return Err(ParseError::Unparsed(stream.remaining_span()));
                }
                *condition = Some(ConditionAst::Not(Box::new(cond)));
            }
            return Ok(true);
        }
        if stream.match_word("block") {
            modifications.push(ContinuousModificationAst::CantBlock);
            return Ok(true);
        }
        if stream.match_word("be") && stream.match_word("blocked") {
            let cp_by = stream.checkpoint();
            if stream.match_word("by")
                && stream.match_word("more")
                && stream.match_word("than")
                && stream.match_exact_token(&Token::Number(1))
                && stream.match_word("creature")
            {
                modifications.push(ContinuousModificationAst::CantBeBlockedByMoreThanOne);
            } else {
                stream.restore(cp_by);
                if matches!(stream.peek_word(), Some("by" | "except")) {
                    return Err(ParseError::Unparsed(stream.remaining_span()));
                }
                modifications.push(ContinuousModificationAst::CantBeBlocked);
            }
            return Ok(true);
        }
        stream.restore(cp);
        return Ok(false);
    }

    // "attacks each combat if able"
    if stream.match_word("attacks")
        && stream.match_word("each")
        && stream.match_word("combat")
        && stream.match_word("if")
        && stream.match_word("able")
    {
        modifications.push(ContinuousModificationAst::AttacksEachCombatIfAble);
        return Ok(true);
    }
    stream.restore(cp);

    // "lose all abilities" / "loses all abilities"
    if (stream.match_word("lose") || stream.match_word("loses"))
        && stream.match_word("all")
        && stream.match_word("abilities")
    {
        modifications.push(ContinuousModificationAst::LoseAllAbilities);
        return Ok(true);
    }
    stream.restore(cp);

    // "get" / "gets" +P/+T [for each <noun phrase>]
    if stream.match_word("get") || stream.match_word("gets") {
        if let Some(Token::Pt(p, t)) = stream.peek_token().cloned() {
            stream.next();
            let cp_each = stream.checkpoint();
            if stream.match_word("for") && stream.match_word("each") {
                let np = parse_noun_phrase(stream)?;
                modifications.push(ContinuousModificationAst::ModifyPtPer {
                    power: p,
                    toughness: t,
                    per: ValueAst::Count(Box::new(np)),
                });
            } else {
                stream.restore(cp_each);
                modifications.push(ContinuousModificationAst::ModifyPt {
                    power: p,
                    toughness: t,
                });
            }
            return Ok(true);
        }
        stream.restore(cp);
        return Ok(false);
    }

    // "have" / "has" / "gain" / "gains": keywords and quoted abilities
    if stream.match_word("have")
        || stream.match_word("has")
        || stream.match_word("gain")
        || stream.match_word("gains")
    {
        let quoted = quote_ahead(stream);
        match parse_grants(stream) {
            Ok(grants) => {
                modifications.extend(grants);
                return Ok(true);
            }
            // A quoted ability that does not parse is the failure to report, not a clause that
            // merely is not there.
            Err(e) if quoted => return Err(e),
            Err(_) => {
                stream.restore(cp);
                return Ok(false);
            }
        }
    }

    // "is" / "are" every creature type
    if stream.match_word("is") || stream.match_word("are") {
        if stream.match_word("every") && stream.match_word("creature") && stream.match_word("type")
        {
            modifications.push(ContinuousModificationAst::AllCreatureTypes);
            return Ok(true);
        }
        if let Some(mods) = parse_type_change(stream)? {
            modifications.extend(mods);
            return Ok(true);
        }
        stream.restore(cp);
        return Ok(false);
    }

    // "cost" / "costs" <mana> less / more [to cast]
    if stream.match_word("cost") || stream.match_word("costs") {
        if let Some(Token::Mana(mc)) = stream.peek_token().cloned() {
            stream.next();
            if stream.match_word("less") {
                let _ = stream.match_word("to") && stream.match_word("cast");
                if mc.x > 0 {
                    // "costs {X} less to cast, where X is <value>"
                    if mc.x == 1
                        && mc.mana_value() == 0
                        && stream.match_exact_token(&Token::Comma)
                        && stream.match_word("where")
                        && stream.match_exact_token(&Token::Variable('X'))
                        && stream.match_word("is")
                    {
                        let value = parse_value_expression(stream)?;
                        modifications.push(ContinuousModificationAst::CostReductionGeneric(value));
                        return Ok(true);
                    }
                    stream.restore(cp);
                    return Ok(false);
                }
                modifications.push(ContinuousModificationAst::CostReduction(mc));
                return Ok(true);
            } else if stream.match_word("more") {
                let _ = stream.match_word("to") && stream.match_word("cast");
                modifications.push(ContinuousModificationAst::CostIncrease(mc));
                return Ok(true);
            }
        }
        stream.restore(cp);
        return Ok(false);
    }

    stream.restore(cp);
    Ok(false)
}

/// Parses a condition after "as long as", "unless" or "if".
pub fn parse_condition(stream: &mut TokenStream) -> Result<ConditionAst, ParseError> {
    let cp = stream.checkpoint();

    // "it's your turn"
    if stream.match_word("it's") || (stream.match_word("it") && stream.match_word("is")) {
        if stream.match_word("your") && stream.match_word("turn") {
            return Ok(ConditionAst::YourTurn);
        }
        stream.restore(cp);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    stream.restore(cp);

    // "it targets <noun phrase>"
    if stream.match_word("it") && stream.match_word("targets") {
        let np = parse_noun_phrase(stream)?;
        return Ok(ConditionAst::TargetsMatch(np));
    }
    stream.restore(cp);

    // "an opponent controls no <noun phrase>"
    if stream.match_word("an") && stream.match_word("opponent") && stream.match_word("controls") {
        if stream.match_word("no") {
            let mut filter = parse_noun_phrase(stream)?;
            filter.qualifiers.push(QualifierAst::AnOpponentControls);
            return Ok(ConditionAst::ControlCount {
                filter,
                cmp: mtg_ir::obj_ref::Cmp::Equal,
                count: ValueAst::Fixed(0),
            });
        }
        stream.restore(cp);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    stream.restore(cp);

    // "you control <noun phrase>" / "you control N or more <noun phrase>"
    if stream.match_word("you") && stream.match_word("control") {
        if stream.match_word("no") {
            let filter = parse_noun_phrase(stream)?;
            return Ok(ConditionAst::ControlCount {
                filter,
                cmp: mtg_ir::obj_ref::Cmp::Equal,
                count: ValueAst::Fixed(0),
            });
        }
        let cp_count = stream.checkpoint();
        if let Some(Token::Number(n)) = stream.peek_token().cloned() {
            stream.next();
            if stream.match_word("or") && stream.match_word("more") {
                let filter = parse_noun_phrase(stream)?;
                return Ok(ConditionAst::ControlCount {
                    filter,
                    cmp: mtg_ir::obj_ref::Cmp::GreaterOrEqual,
                    count: ValueAst::Fixed(n),
                });
            }
            stream.restore(cp_count);
        }
        let np = parse_noun_phrase(stream)?;
        return Ok(ConditionAst::YouControl(np));
    }
    stream.restore(cp);

    // "you have N or more life"
    if stream.match_word("you") && stream.match_word("have") {
        let value = crate::grammar::noun_phrase::parse_value(stream)?;
        let cmp = if stream.match_word("or") {
            if stream.match_word("more") || stream.match_word("greater") {
                mtg_ir::obj_ref::Cmp::GreaterOrEqual
            } else if stream.match_word("less") || stream.match_word("fewer") {
                mtg_ir::obj_ref::Cmp::LessOrEqual
            } else {
                return Err(ParseError::Unparsed(stream.remaining_span()));
            }
        } else {
            mtg_ir::obj_ref::Cmp::Equal
        };
        if stream.match_word("life") {
            return Ok(ConditionAst::LifeTotal { cmp, value });
        }
        stream.restore(cp);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    stream.restore(cp);

    // "it has a shield counter on it"
    if stream.match_exact_token(&Token::SelfRef) || stream.match_word("it") {
        if (stream.match_word("has") || stream.match_word("have"))
            && (stream.match_word("a") || stream.match_word("an"))
        {
            if let Some(counter) = crate::grammar::noun_phrase::parse_counter_kind(stream) {
                if stream.match_word("counter")
                    && stream.match_word("on")
                    && (stream.match_exact_token(&Token::SelfRef) || stream.match_word("it"))
                {
                    return Ok(ConditionAst::HasCounter { counter });
                }
            }
        }
    }
    stream.restore(cp);
    Err(ParseError::Unparsed(stream.remaining_span()))
}

/// What a "deals damage" trigger says the damage goes to: "to an opponent", "to a player or
/// planeswalker", "to a player". No "to" means any recipient.
fn parse_damage_target_filter(stream: &mut TokenStream) -> mtg_ir::trigger::DamageTargetFilter {
    use mtg_ir::trigger::{DamageTargetFilter, PlayerFilter};
    if !stream.match_word("to") {
        return DamageTargetFilter::Any;
    }
    if (stream.match_word("an") && stream.match_word("opponent"))
        || ((stream.match_word("one") || stream.match_exact_token(&Token::Number(1)))
            && stream.match_word("of")
            && stream.match_word("your")
            && (stream.match_word("opponents") || stream.match_word("opponent")))
        || (stream.match_word("your")
            && (stream.match_word("opponents") || stream.match_word("opponent")))
    {
        return DamageTargetFilter::Player(PlayerFilter::Opponent);
    }
    let cp = stream.checkpoint();
    if stream.match_word("a")
        && stream.match_word("player")
        && stream.match_word("or")
        && (stream.match_word("planeswalker")
            || (stream.match_word("a") && stream.match_word("planeswalker")))
    {
        return DamageTargetFilter::PlayerOrPlaneswalker;
    }
    stream.restore(cp);
    if stream.match_word("a") || stream.match_word("any") {
        let _ = stream.match_word("player");
        return DamageTargetFilter::Player(PlayerFilter::Any);
    }
    DamageTargetFilter::Any
}

/// Matches "leaves the battlefield" or "leave the battlefield" (rule 603.6c). Another zone,
/// such as "leaves your graveyard", does not match, and the stream stays where it was.
fn match_leaves_the_battlefield(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    if (stream.match_word("leaves") || stream.match_word("leave"))
        && stream.match_word("the")
        && stream.match_word("battlefield")
    {
        return true;
    }
    stream.restore(cp);
    false
}

pub fn parse_triggered_line(stream: &mut TokenStream) -> Result<Option<AbilityAst>, ParseError> {
    let Some(first_word) = stream.peek_word().map(|w| w.to_lowercase()) else {
        return Ok(None);
    };

    let trigger = match first_word.as_str() {
        "when" => {
            stream.next();
            // Check for "~ enters the battlefield" or "~ enters"
            if stream.match_exact_token(&Token::SelfRef) {
                if stream.match_word("enters") {
                    let _ = stream.match_word("the");
                    let _ = stream.match_word("battlefield");
                    TriggerAst::When(EventPatternAst::ZoneChange {
                        filter: NounPhraseAst::self_ref(),
                        from: None,
                        to: Some(mtg_ir::zone::ZoneKind::Battlefield),
                    })
                } else if stream.match_word("attacks") {
                    let alone = stream.match_word("alone");
                    TriggerAst::When(EventPatternAst::Attacks {
                        filter: NounPhraseAst::self_ref(),
                        alone,
                    })
                } else if stream.match_word("dies") {
                    TriggerAst::When(EventPatternAst::Dies {
                        filter: NounPhraseAst::self_ref(),
                    })
                } else if stream.match_word("leaves") {
                    let _ = stream.match_word("the");
                    let _ = stream.match_word("battlefield");
                    TriggerAst::When(EventPatternAst::ZoneChange {
                        filter: NounPhraseAst::self_ref(),
                        from: Some(mtg_ir::zone::ZoneKind::Battlefield),
                        to: None,
                    })
                } else if stream.match_word("is") && stream.match_word("defeated") {
                    TriggerAst::When(EventPatternAst::BattleDefeated {
                        filter: NounPhraseAst::self_ref(),
                    })
                } else {
                    return Ok(None);
                }
            } else {
                let Ok(np) = parse_noun_phrase(stream) else {
                    return Ok(None);
                };
                if stream.match_word("dies") {
                    TriggerAst::When(EventPatternAst::Dies { filter: np })
                } else if stream.match_word("enters") {
                    let _ = stream.match_word("the");
                    let _ = stream.match_word("battlefield");
                    TriggerAst::When(EventPatternAst::ZoneChange {
                        filter: np,
                        from: None,
                        to: Some(mtg_ir::zone::ZoneKind::Battlefield),
                    })
                } else if stream.match_word("attacks") {
                    let alone = stream.match_word("alone");
                    TriggerAst::When(EventPatternAst::Attacks { filter: np, alone })
                } else if stream.match_word("is") && stream.match_word("defeated") {
                    TriggerAst::When(EventPatternAst::BattleDefeated { filter: np })
                } else {
                    return Ok(None);
                }
            }
        }
        "whenever" => {
            stream.next();
            let one_or_more = {
                let cp_oom = stream.checkpoint();
                let is_one =
                    stream.match_word("one") || stream.match_exact_token(&Token::Number(1));
                if is_one && stream.match_word("or") && stream.match_word("more") {
                    true
                } else {
                    stream.restore(cp_oom);
                    false
                }
            };

            let pattern = if stream.match_exact_token(&Token::SelfRef) {
                if stream.match_word("attacks") {
                    if stream.match_word("and")
                        && (stream.match_word("isn't") || stream.match_word("isnt"))
                        && stream.match_word("blocked")
                    {
                        EventPatternAst::Unblocked {
                            attacker: NounPhraseAst::self_ref(),
                        }
                    } else {
                        let alone = stream.match_word("alone");
                        EventPatternAst::Attacks {
                            filter: NounPhraseAst::self_ref(),
                            alone,
                        }
                    }
                } else if stream.match_word("blocks") {
                    EventPatternAst::Blocks {
                        blocker: NounPhraseAst::self_ref(),
                        attacker: None,
                    }
                } else if stream.match_word("deals") {
                    let combat_only = stream.match_word("combat");
                    let _ = stream.match_word("damage");
                    let target = parse_damage_target_filter(stream);
                    EventPatternAst::DealsDamage {
                        source: NounPhraseAst::self_ref(),
                        target,
                        combat_only,
                    }
                } else if stream.match_word("becomes") {
                    if stream.match_word("tapped") {
                        EventPatternAst::BecomesTapped {
                            filter: NounPhraseAst::self_ref(),
                        }
                    } else if stream.match_word("untapped") {
                        EventPatternAst::BecomesUntapped {
                            filter: NounPhraseAst::self_ref(),
                        }
                    } else if stream.match_word("the") && stream.match_word("target") {
                        if !(stream.match_word("of")
                            && stream.match_word("a")
                            && stream.match_word("spell")
                            && stream.match_word("or")
                            && stream.match_word("ability"))
                        {
                            return Err(ParseError::Unparsed(stream.remaining_span()));
                        }
                        EventPatternAst::BecomesTarget {
                            target: NounPhraseAst::self_ref(),
                            targeter: None,
                        }
                    } else if stream.match_word("attached") {
                        EventPatternAst::Attached {
                            attachment: NounPhraseAst::self_ref(),
                            target: None,
                        }
                    } else if stream.match_word("unattached") {
                        EventPatternAst::Unattached {
                            attachment: NounPhraseAst::self_ref(),
                        }
                    } else {
                        return Ok(None);
                    }
                } else if stream.match_word("is") {
                    if stream.match_word("exiled") {
                        EventPatternAst::ZoneChange {
                            filter: NounPhraseAst::self_ref(),
                            from: None,
                            to: Some(mtg_ir::zone::ZoneKind::Exile),
                        }
                    } else if stream.match_word("sacrificed") {
                        EventPatternAst::Sacrificed {
                            filter: NounPhraseAst::self_ref(),
                        }
                    } else if stream.match_word("unblocked") {
                        EventPatternAst::Unblocked {
                            attacker: NounPhraseAst::self_ref(),
                        }
                    } else if stream.match_word("turned")
                        && stream.match_word("face")
                        && stream.match_word("up")
                    {
                        EventPatternAst::TurnedFaceUp {
                            filter: NounPhraseAst::self_ref(),
                        }
                    } else if stream.match_word("defeated") {
                        EventPatternAst::BattleDefeated {
                            filter: NounPhraseAst::self_ref(),
                        }
                    } else {
                        return Ok(None);
                    }
                } else if stream.match_word("transforms") {
                    EventPatternAst::Transforms {
                        filter: NounPhraseAst::self_ref(),
                    }
                } else if stream.match_word("enters") {
                    let _ = stream.match_word("the");
                    let _ = stream.match_word("battlefield");
                    EventPatternAst::ZoneChange {
                        filter: NounPhraseAst::self_ref(),
                        from: None,
                        to: Some(mtg_ir::zone::ZoneKind::Battlefield),
                    }
                } else if stream.match_word("dies") {
                    EventPatternAst::Dies {
                        filter: NounPhraseAst::self_ref(),
                    }
                } else if match_leaves_the_battlefield(stream) {
                    EventPatternAst::ZoneChange {
                        filter: NounPhraseAst::self_ref(),
                        from: Some(mtg_ir::zone::ZoneKind::Battlefield),
                        to: None,
                    }
                } else {
                    return Ok(None);
                }
            } else if stream.match_word("you") {
                if stream.match_word("cast") {
                    let mut order = None;
                    if stream.match_word("your") {
                        if stream.match_word("first") {
                            order = Some(1);
                        } else if stream.match_word("second") {
                            order = Some(2);
                        }
                        let _ = stream.match_word("spell");
                        let _ = stream.match_word("each");
                        let _ = stream.match_word("turn");
                    }
                    let np = if order.is_some() {
                        NounPhraseAst {
                            determiner: None,
                            adjectives: Vec::new(),
                            head: HeadNounAst::Spell,
                            qualifiers: Vec::new(),
                        }
                    } else {
                        parse_noun_phrase(stream)?
                    };

                    let mut from_zone = None;
                    let cp_fz = stream.checkpoint();
                    if stream.match_word("from") {
                        if stream.match_word("your") && stream.match_word("graveyard") {
                            from_zone = Some(mtg_ir::zone::ZoneKind::Graveyard);
                        } else if stream.match_word("exile") {
                            from_zone = Some(mtg_ir::zone::ZoneKind::Exile);
                        } else {
                            stream.restore(cp_fz);
                        }
                    }

                    EventPatternAst::SpellCast {
                        filter: np,
                        caster: mtg_ir::trigger::PlayerFilter::You,
                        order,
                        from_zone,
                    }
                } else if stream.match_word("draw") {
                    let mut order = None;
                    if stream.match_word("your") && stream.match_word("second") {
                        order = Some(2);
                        let _ = stream.match_word("card");
                        let _ = stream.match_word("each");
                        let _ = stream.match_word("turn");
                    } else {
                        let _ = stream.match_word("a");
                        let _ = stream.match_word("card");
                    }
                    EventPatternAst::DrawCard {
                        player: mtg_ir::trigger::PlayerFilter::You,
                        order,
                    }
                } else if stream.match_word("gain") || stream.match_word("gains") {
                    let _ = stream.match_word("life");
                    EventPatternAst::LifeGained {
                        player: mtg_ir::trigger::PlayerFilter::You,
                    }
                } else if stream.match_word("lose") || stream.match_word("loses") {
                    let _ = stream.match_word("life");
                    EventPatternAst::LifeLost {
                        player: mtg_ir::trigger::PlayerFilter::You,
                    }
                } else if stream.match_word("create") || stream.match_word("creates") {
                    let np = parse_noun_phrase(stream)?;
                    EventPatternAst::TokenCreated {
                        filter: np,
                        player: mtg_ir::trigger::PlayerFilter::You,
                    }
                } else if stream.match_word("sacrifice") || stream.match_word("sacrifices") {
                    let np = parse_noun_phrase(stream)?;
                    EventPatternAst::Sacrificed { filter: np }
                } else if stream.match_word("play") || stream.match_word("plays") {
                    let _ = stream.match_word("a");
                    let _ = stream.match_word("land");
                    EventPatternAst::LandPlayed {
                        player: mtg_ir::trigger::PlayerFilter::You,
                    }
                } else if stream.match_word("scry") || stream.match_word("scries") {
                    EventPatternAst::Scry {
                        player: mtg_ir::trigger::PlayerFilter::You,
                    }
                } else if stream.match_word("surveil") || stream.match_word("surveils") {
                    EventPatternAst::Surveil {
                        player: mtg_ir::trigger::PlayerFilter::You,
                    }
                } else if stream.match_word("proliferate") || stream.match_word("proliferates") {
                    EventPatternAst::Proliferate {
                        player: mtg_ir::trigger::PlayerFilter::You,
                    }
                } else if stream.match_word("cycle") || stream.match_word("cycles") {
                    let np = parse_noun_phrase(stream)?;
                    EventPatternAst::Cycle {
                        player: mtg_ir::trigger::PlayerFilter::You,
                        filter: np,
                    }
                } else {
                    return Ok(None);
                }
            } else {
                let np = parse_noun_phrase(stream)?;
                if stream.match_word("dies") || stream.match_word("die") {
                    EventPatternAst::Dies { filter: np }
                } else if match_leaves_the_battlefield(stream) {
                    EventPatternAst::ZoneChange {
                        filter: np,
                        from: Some(mtg_ir::zone::ZoneKind::Battlefield),
                        to: None,
                    }
                } else if stream.match_word("enters") {
                    let _ = stream.match_word("the");
                    let _ = stream.match_word("battlefield");
                    EventPatternAst::ZoneChange {
                        filter: np,
                        from: None,
                        to: Some(mtg_ir::zone::ZoneKind::Battlefield),
                    }
                } else if stream.match_word("attacks") || stream.match_word("attack") {
                    let alone = stream.match_word("alone");
                    EventPatternAst::Attacks { filter: np, alone }
                } else if stream.match_word("deals") || stream.match_word("deal") {
                    let combat_only = stream.match_word("combat");
                    let _ = stream.match_word("damage");
                    let target = parse_damage_target_filter(stream);
                    EventPatternAst::DealsDamage {
                        source: np,
                        target,
                        combat_only,
                    }
                } else if stream.match_word("becomes") {
                    if stream.match_word("tapped") {
                        EventPatternAst::BecomesTapped { filter: np }
                    } else if stream.match_word("untapped") {
                        EventPatternAst::BecomesUntapped { filter: np }
                    } else if stream.match_word("the") && stream.match_word("target") {
                        if !(stream.match_word("of")
                            && stream.match_word("a")
                            && stream.match_word("spell")
                            && stream.match_word("or")
                            && stream.match_word("ability"))
                        {
                            return Err(ParseError::Unparsed(stream.remaining_span()));
                        }
                        EventPatternAst::BecomesTarget {
                            target: np,
                            targeter: None,
                        }
                    } else if stream.match_word("attached") {
                        EventPatternAst::Attached {
                            attachment: np,
                            target: None,
                        }
                    } else if stream.match_word("unattached") {
                        EventPatternAst::Unattached { attachment: np }
                    } else {
                        return Ok(None);
                    }
                } else if stream.match_word("is") {
                    if stream.match_word("exiled") {
                        EventPatternAst::ZoneChange {
                            filter: np,
                            from: None,
                            to: Some(mtg_ir::zone::ZoneKind::Exile),
                        }
                    } else if stream.match_word("sacrificed") {
                        EventPatternAst::Sacrificed { filter: np }
                    } else if stream.match_word("unblocked") {
                        EventPatternAst::Unblocked { attacker: np }
                    } else if stream.match_word("turned")
                        && stream.match_word("face")
                        && stream.match_word("up")
                    {
                        EventPatternAst::TurnedFaceUp { filter: np }
                    } else if stream.match_word("defeated") {
                        EventPatternAst::BattleDefeated { filter: np }
                    } else if stream.match_word("countered") {
                        EventPatternAst::CounterSpell { target: np }
                    } else if stream.match_word("put") {
                        let _ = stream.match_word("into");
                        let _ = stream.match_word("a");
                        let _ = stream.match_word("graveyard");
                        let _ = stream.match_word("from");
                        let _ = stream.match_word("anywhere");
                        EventPatternAst::ZoneChange {
                            filter: np,
                            from: None,
                            to: Some(mtg_ir::zone::ZoneKind::Graveyard),
                        }
                    } else {
                        return Ok(None);
                    }
                } else if stream.match_word("explores") {
                    EventPatternAst::Explore { filter: np }
                } else if stream.match_word("fights") {
                    EventPatternAst::Fight { filter: np }
                } else if stream.match_word("transforms") {
                    EventPatternAst::Transforms { filter: np }
                } else {
                    return Ok(None);
                }
            };
            TriggerAst::Whenever {
                pattern,
                one_or_more,
            }
        }
        "at" => {
            stream.next();
            if stream.match_word("the") && stream.match_word("beginning") && stream.match_word("of")
            {
                if stream.match_word("your") {
                    if stream.match_word("upkeep") {
                        TriggerAst::At {
                            step: mtg_ir::trigger::StepPattern::BeginningOfUpkeep,
                            whose: mtg_ir::trigger::PlayerFilter::You,
                        }
                    } else if stream.match_word("end") && stream.match_word("step") {
                        TriggerAst::At {
                            step: mtg_ir::trigger::StepPattern::BeginningOfEndStep,
                            whose: mtg_ir::trigger::PlayerFilter::You,
                        }
                    } else if stream.match_word("combat") {
                        let whose = if stream.match_word("on")
                            && stream.match_word("your")
                            && stream.match_word("turn")
                        {
                            mtg_ir::trigger::PlayerFilter::You
                        } else {
                            mtg_ir::trigger::PlayerFilter::Any
                        };
                        TriggerAst::At {
                            step: mtg_ir::trigger::StepPattern::BeginningOfCombat,
                            whose,
                        }
                    } else {
                        return Ok(None);
                    }
                } else if (stream.match_word("each") || stream.match_word("the"))
                    && stream.match_word("end")
                    && stream.match_word("step")
                {
                    TriggerAst::At {
                        step: mtg_ir::trigger::StepPattern::BeginningOfEndStep,
                        whose: mtg_ir::trigger::PlayerFilter::Any,
                    }
                } else if stream.match_word("combat") {
                    let whose = if stream.match_word("on")
                        && stream.match_word("your")
                        && stream.match_word("turn")
                    {
                        mtg_ir::trigger::PlayerFilter::You
                    } else {
                        mtg_ir::trigger::PlayerFilter::Any
                    };
                    TriggerAst::At {
                        step: mtg_ir::trigger::StepPattern::BeginningOfCombat,
                        whose,
                    }
                } else {
                    return Ok(None);
                }
            } else if stream.match_word("the")
                && stream.match_word("end")
                && stream.match_word("of")
                && stream.match_word("combat")
            {
                TriggerAst::At {
                    step: mtg_ir::trigger::StepPattern::EndOfCombat,
                    whose: mtg_ir::trigger::PlayerFilter::Any,
                }
            } else {
                return Ok(None);
            }
        }
        _ => return Ok(None),
    };

    // Separating comma
    if !stream.match_exact_token(&Token::Comma) {
        return Ok(None);
    }

    // Intervening "if" check
    let mut intervening_if = None;
    if stream.match_word("if") {
        intervening_if = Some(parse_condition(stream)?);
        let _ = stream.match_exact_token(&Token::Comma);
    }

    // Optional "you may" or "<subject> may"
    let cp_opt = stream.checkpoint();
    let optional = if stream.match_word("you") && stream.match_word("may") {
        true
    } else {
        let cp_sub = stream.checkpoint();
        let (_sub, has_sub) = crate::grammar::verb::try_parse_subject(stream);
        if has_sub && stream.peek_word() == Some("may") {
            stream.restore(cp_sub);
            stream.may_allowed = true;
            true
        } else {
            stream.restore(cp_opt);
            false
        }
    };

    // Parse effect sentences
    let mut sentences = Vec::new();
    let mut limit = None;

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

        // Check for limit: "This ability triggers only once each turn."
        if stream.match_word("this")
            && stream.match_word("ability")
            && stream.match_word("triggers")
            && stream.match_word("only")
            && stream.match_word("once")
            && stream.match_word("each")
            && stream.match_word("turn")
        {
            limit = Some(mtg_ir::trigger::TriggerLimit::OnceEachTurn);
            let _ = stream.match_exact_token(&Token::Period);
            continue;
        }

        let prev = stream.checkpoint();
        let sentence = parse_sentence(stream)?;
        stream.may_allowed = false;
        if stream.pos() == prev {
            break;
        }
        sentences.push(sentence);
    }
    stream.may_allowed = false;

    if sentences.is_empty() {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    // One flag covers every effect of the ability, so "you may" over several sentences would
    // make the later sentences optional too.
    if optional && sentences.len() > 1 {
        return Err(ParseError::Unparsed(
            "\"may\" over several sentences".to_string(),
        ));
    }

    Ok(Some(AbilityAst::Triggered(TriggeredAbilityAst {
        trigger,
        effects: sentences,
        optional,
        intervening_if,
        limit,
    })))
}

/// Parses one or more sentences in the stream.
pub fn parse_sentences(stream: &mut TokenStream) -> Result<Vec<SentenceAst>, ParseError> {
    let mut sentences = Vec::new();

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

        // "It can't be regenerated." changes nothing here: the game has no regeneration.
        if skip_regeneration_rider(stream) {
            continue;
        }

        let prev_pos = stream.checkpoint();
        let sentence = parse_sentence(stream)?;
        if stream.pos() == prev_pos {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        sentences.push(sentence);
    }

    Ok(sentences)
}

fn parse_restrictions(stream: &mut TokenStream) -> Vec<mtg_ir::ability::ActivationRestriction> {
    let cp = stream.checkpoint();
    let mut restrictions = Vec::new();
    if stream.match_word("activate") {
        let _ = stream.match_word("this");
        let _ = stream.match_word("ability");
        if stream.match_word("only") {
            let mut matched_any = false;
            loop {
                if stream.match_word("as") && stream.match_word("a") && stream.match_word("sorcery")
                {
                    restrictions.push(mtg_ir::ability::ActivationRestriction::SorcerySpeed);
                    matched_any = true;
                } else if stream.match_word("once")
                    && (stream.match_word("each") || stream.match_word("a"))
                    && stream.match_word("turn")
                {
                    restrictions.push(mtg_ir::ability::ActivationRestriction::OncePerTurn);
                    matched_any = true;
                } else {
                    break;
                }
                if stream.match_word("and") {
                    let _ = stream.match_word("only");
                    continue;
                }
                break;
            }
            if matched_any {
                let _ = stream.match_exact_token(&Token::Period);
                return restrictions;
            }
        }
    }
    stream.restore(cp);
    restrictions
}

fn skip_regeneration_rider(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    if (stream.match_word("it") || stream.match_word("they"))
        && (stream.match_word("can't") || stream.match_word("cant"))
        && stream.match_word("be")
        && stream.match_word("regenerated")
    {
        let _ = stream.match_exact_token(&Token::Period);
        return true;
    }
    stream.restore(cp);
    false
}

/// Parses a single sentence: leading modifiers, verb clauses, trailing for-each, where X is.
pub fn parse_sentence(stream: &mut TokenStream) -> Result<SentenceAst, ParseError> {
    let mut for_each: Option<ForEachAst> = None;
    let mut where_x: Option<ValueAst> = None;
    let mut verbs = Vec::new();

    // 1. Check for "At the beginning of the next end step,"
    let cp_delayed = stream.checkpoint();
    if stream.match_word("at")
        && stream.match_word("the")
        && stream.match_word("beginning")
        && stream.match_word("of")
        && stream.match_word("the")
        && stream.match_word("next")
        && stream.match_word("end")
        && stream.match_word("step")
    {
        let _ = stream.match_exact_token(&Token::Comma);
        let inner_sentence = parse_sentence(stream)?;
        let ability = TriggeredAbilityAst {
            trigger: TriggerAst::At {
                step: mtg_ir::trigger::StepPattern::BeginningOfEndStep,
                whose: mtg_ir::trigger::PlayerFilter::Any,
            },
            effects: vec![inner_sentence],
            optional: false,
            intervening_if: None,
            limit: None,
        };
        verbs.push(VerbAst::CreateDelayedTrigger {
            ability: Box::new(ability),
            one_shot: true,
            until_end_of_turn: true,
        });
        return Ok(SentenceAst {
            verbs,
            for_each: None,
            where_x: None,
        });
    }
    stream.restore(cp_delayed);

    // 2. Check for "When that creature leaves the battlefield,"
    let cp_ltb = stream.checkpoint();
    if stream.match_word("when")
        && stream.match_word("that")
        && (stream.match_word("creature") || stream.match_word("permanent"))
        && stream.match_word("leaves")
    {
        let _ = stream.match_word("the");
        let _ = stream.match_word("battlefield");
        let _ = stream.match_exact_token(&Token::Comma);
        let inner_sentence = parse_sentence(stream)?;
        let that_np = NounPhraseAst {
            determiner: None,
            adjectives: Vec::new(),
            head: HeadNounAst::ThatCreature,
            qualifiers: Vec::new(),
        };
        let ability = TriggeredAbilityAst {
            trigger: TriggerAst::When(EventPatternAst::ZoneChange {
                filter: that_np,
                from: Some(mtg_ir::zone::ZoneKind::Battlefield),
                to: None,
            }),
            effects: vec![inner_sentence],
            optional: false,
            intervening_if: None,
            limit: None,
        };
        verbs.push(VerbAst::CreateDelayedTrigger {
            ability: Box::new(ability),
            one_shot: true,
            until_end_of_turn: false,
        });
        return Ok(SentenceAst {
            verbs,
            for_each: None,
            where_x: None,
        });
    }
    stream.restore(cp_ltb);

    // 3. Check for "Until end of turn, whenever <event>, <effects>" or "Until end of turn, <effect>"
    let cp_dur = stream.checkpoint();
    if stream.match_word("until")
        && stream.match_word("end")
        && stream.match_word("of")
        && stream.match_word("turn")
    {
        let _ = stream.match_exact_token(&Token::Comma);
        if let Some(w) = stream.peek_word() {
            let w_lower = w.to_lowercase();
            if w_lower == "whenever" || w_lower == "when" {
                if let Some(AbilityAst::Triggered(ta)) = parse_triggered_line(stream)? {
                    verbs.push(VerbAst::CreateDelayedTrigger {
                        ability: Box::new(ta),
                        one_shot: false,
                        until_end_of_turn: true,
                    });
                    return Ok(SentenceAst {
                        verbs,
                        for_each: None,
                        where_x: None,
                    });
                }
            }
        }
        // Duration "until end of turn," parsed fine. Continue attempting the clause after it.
    } else {
        stream.restore(cp_dur);
    }

    // 3b. Check for "When you cast your next <spells> this turn, <effects>"
    let cp_next = stream.checkpoint();
    if stream.match_word("when")
        && stream.match_word("you")
        && stream.match_word("cast")
        && stream.match_word("your")
        && stream.match_word("next")
    {
        if let Ok(filter) = parse_noun_phrase(stream)
            && stream.match_word("this")
            && stream.match_word("turn")
        {
            let _ = stream.match_exact_token(&Token::Comma);
            let inner_sentence = parse_sentence(stream)?;
            let ability = TriggeredAbilityAst {
                trigger: TriggerAst::When(EventPatternAst::SpellCast {
                    filter,
                    caster: mtg_ir::trigger::PlayerFilter::You,
                    order: None,
                    from_zone: None,
                }),
                effects: vec![inner_sentence],
                optional: false,
                intervening_if: None,
                limit: None,
            };
            verbs.push(VerbAst::CreateDelayedTrigger {
                ability: Box::new(ability),
                one_shot: true,
                until_end_of_turn: true,
            });
            return Ok(SentenceAst {
                verbs,
                for_each: None,
                where_x: None,
            });
        }
    }
    stream.restore(cp_next);

    // 4. Check for "When you do, <effects>"
    let cp_ref = stream.checkpoint();
    if stream.match_word("when") && stream.match_word("you") && stream.match_word("do") {
        let _ = stream.match_exact_token(&Token::Comma);
        let inner_sentence = parse_sentence(stream)?;
        let ability = TriggeredAbilityAst {
            trigger: TriggerAst::When(EventPatternAst::AbilityActivated {
                filter: NounPhraseAst::self_ref(),
                not_mana: false,
            }),
            effects: vec![inner_sentence],
            optional: false,
            intervening_if: None,
            limit: None,
        };
        verbs.push(VerbAst::ReflexiveTrigger {
            ability: Box::new(ability),
        });
        return Ok(SentenceAst {
            verbs,
            for_each: None,
            where_x: None,
        });
    }
    stream.restore(cp_ref);

    // Check for leading "For each opponent," or "For each player,"
    let cp_lead = stream.checkpoint();
    if stream.match_word("for") && stream.match_word("each") {
        if stream.match_word("opponent") {
            let _ = stream.match_exact_token(&Token::Comma);
            for_each = Some(ForEachAst::Leading(SubjectAst::EachOpponent));
        } else if stream.match_word("player") {
            let _ = stream.match_exact_token(&Token::Comma);
            for_each = Some(ForEachAst::Leading(SubjectAst::EachPlayer));
        } else {
            stream.restore(cp_lead);
        }
    }

    // Parse main verb clause
    let verb = parse_verb_clause(stream)?;
    verbs.push(verb);

    // "<effect> unless you pay <cost>"
    if verbs.len() == 1 {
        let cp_unless = stream.checkpoint();
        if stream.match_word("unless") && stream.match_word("you") && stream.match_word("pay") {
            let cost = if let Some(Token::Mana(mc)) = stream.peek_token().cloned() {
                stream.next();
                vec![CostAst::Mana(mc)]
            } else {
                let amount = crate::grammar::noun_phrase::parse_value(stream)?;
                if !stream.match_word("life") {
                    return Err(ParseError::Unparsed(stream.remaining_span()));
                }
                vec![CostAst::PayLife(amount)]
            };
            let verb = verbs.remove(0);
            verbs.push(VerbAst::UnlessPays {
                cost,
                verb: Box::new(verb),
            });
        } else {
            stream.restore(cp_unless);
        }
    }

    // More clauses about the same subject: "you draw a card and lose 1 life"
    loop {
        let cp_and = stream.checkpoint();
        if !stream.match_word("and") {
            break;
        }
        let inherited = verbs.last().and_then(verb_subject);
        // Two clauses about a targeted player would each choose a target of their own.
        if matches!(
            inherited,
            Some(SubjectAst::TargetPlayer(_) | SubjectAst::TargetOpponent)
        ) {
            stream.restore(cp_and);
            break;
        }
        match parse_verb_clause_for(stream, inherited) {
            Ok(next) => verbs.push(next),
            Err(_) => {
                stream.restore(cp_and);
                break;
            }
        }
    }

    // Trailing clauses: "for each <noun phrase>", "where X is <value>"
    while stream.has_more() {
        if stream.peek_token() == Some(&Token::Period) {
            stream.next();
            break;
        }

        let cp = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Comma);

        if stream.match_word("for") && stream.match_word("each") {
            let cp_spells = stream.checkpoint();
            if stream.match_word("other")
                && stream.match_word("spell")
                && stream.match_word("cast")
                && stream.match_word("this")
                && stream.match_word("turn")
            {
                for_each = Some(ForEachAst::SpellsCastThisTurn);
                continue;
            }
            stream.restore(cp_spells);
            let np = parse_noun_phrase(stream)?;
            for_each = Some(ForEachAst::Trailing(np));
            continue;
        }

        if stream.match_word("where") {
            if stream.match_exact_token(&Token::Variable('X')) && stream.match_word("is") {
                where_x = Some(parse_value_expression(stream)?);
                continue;
            }
        }

        stream.restore(cp);
        break;
    }

    Ok(SentenceAst {
        verbs,
        for_each,
        where_x,
    })
}

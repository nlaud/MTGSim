//! Parser for lines: the dispatch from an oracle line to its ability kind.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::cost::parse_costs;
use crate::grammar::effect::{
    parse_restrictions, parse_sentence, parse_sentences, skip_regeneration_rider,
};
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::static_ability::parse_static_line;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::parse_triggered_line;
use crate::registry::{is_deckbuilding_keyword, parse_keyword};
use crate::tokenize::Token;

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
    let is_equip = stream.match_word("equip");
    let is_fortify = !is_equip && stream.match_word("fortify");
    if is_equip || is_fortify {
        let cp_cost_first = stream.checkpoint();
        if let Ok(costs) = parse_costs(stream) {
            if !costs.is_empty() {
                let _ = stream.match_exact_token(&Token::Period);
                if !stream.has_more() {
                    let mut target = NounPhraseAst::target_creature_you_control();
                    if is_fortify {
                        // Rule 301.6: a Fortification attaches to a land.
                        target.head = HeadNounAst::Land;
                    }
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

    // a cast-timing line that names a combat point (rule 506.8)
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

    // "Cast this spell only after your upkeep step." (rule 503.2)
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

    // Check for "Morph <cost>", "Megamorph <cost>" and "Disguise <cost>" (rules 702.37, 702.168)
    for (word, make) in [
        ("morph", CostAst::Morph as fn(_) -> CostAst),
        ("megamorph", CostAst::Megamorph as fn(_) -> CostAst),
        ("disguise", CostAst::Disguise as fn(_) -> CostAst),
        ("mutate", CostAst::Mutate as fn(_) -> CostAst),
    ] {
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
    if let Some(ability) = crate::grammar::layout::parse_saga_chapters(stream)? {
        return Ok(Some(ability));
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
        // A colon inside a quoted ability belongs to that ability, not to this line.
        if tok.token == Token::Period || tok.token == Token::Symbol('"') {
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
                // A triggered ability in the same paragraph as a static ability is linked to it
                // (rule 607.2h).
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

    // 5. Regular spell effect sentence(s)
    let sentences = parse_sentences(stream)?;
    if sentences.is_empty() {
        Ok(None)
    } else {
        Ok(Some(AbilityAst::SpellEffect(sentences)))
    }
}

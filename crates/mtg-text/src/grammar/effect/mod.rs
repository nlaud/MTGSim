//! Parser for one-shot effects: sentences made of verb clauses.
//!
//! The verb families live in the sibling files.

pub mod clause;
pub mod combat_entry;
pub mod combat_timing;
pub mod counters;
pub mod exile_link;
pub mod game_state;
pub mod grant;
pub mod library;
pub mod mana;
pub mod pump;
pub mod subject;
pub mod token;
pub mod turn_structure;

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::effect::clause::{parse_verb_clause, parse_verb_clause_for, verb_subject};
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value_expression};
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::parse_triggered_line;
use crate::tokenize::Token;

/// "at the beginning of the next end step" or "of your next upkeep": the step a delayed
/// ability waits for, and whose it is.
fn match_next_step(
    stream: &mut TokenStream,
) -> Option<(mtg_ir::trigger::StepPattern, mtg_ir::trigger::PlayerFilter)> {
    use mtg_ir::trigger::{PlayerFilter, StepPattern};
    let cp = stream.checkpoint();
    if ["at", "the", "beginning", "of"]
        .iter()
        .all(|word| stream.match_word(word))
    {
        if stream.match_word("the")
            && stream.match_word("next")
            && stream.match_word("end")
            && stream.match_word("step")
        {
            return Some((StepPattern::BeginningOfEndStep, PlayerFilter::Any));
        }
        if stream.match_word("your") && stream.match_word("next") && stream.match_word("upkeep") {
            return Some((StepPattern::BeginningOfUpkeep, PlayerFilter::You));
        }
    }
    stream.restore(cp);
    None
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
        let mut sentence = parse_sentence(stream)?;
        if stream.pos() == prev_pos {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }

        // Attach coin-flip outcome clauses ("If you win the flip, ...", "If you lose the flip, ...",
        // "If it comes up heads, ...", "If it comes up tails, ...") onto `FlipCoin`.
        if let Some(VerbAst::FlipCoin {
            check_face_only,
            on_win,
            on_lose,
            on_heads,
            on_tails,
            ..
        }) = sentence.verbs.last_mut()
        {
            let mut saw_win_lose = false;
            let mut saw_face = false;
            while stream.has_more() {
                while stream.peek_token() == Some(&Token::Period) {
                    stream.next();
                }
                let cp_if = stream.checkpoint();
                if !stream.match_word("if") {
                    stream.restore(cp_if);
                    break;
                }
                let cp_branch = stream.checkpoint();
                let wins = stream.match_word("you")
                    && stream.match_word("win")
                    && (stream.match_word("the") || stream.match_word("that"))
                    && stream.match_word("flip");
                if !wins {
                    stream.restore(cp_branch);
                }
                let loses = !wins
                    && stream.match_word("you")
                    && stream.match_word("lose")
                    && (stream.match_word("the") || stream.match_word("that"))
                    && stream.match_word("flip");
                if !wins && !loses {
                    stream.restore(cp_branch);
                }
                let branch = if wins {
                    saw_win_lose = true;
                    Some(&mut *on_win)
                } else if loses {
                    saw_win_lose = true;
                    Some(&mut *on_lose)
                } else if stream.match_word("it")
                    && stream.match_word("comes")
                    && stream.match_word("up")
                {
                    if stream.match_word("heads") {
                        saw_face = true;
                        Some(&mut *on_heads)
                    } else if stream.match_word("tails") {
                        saw_face = true;
                        Some(&mut *on_tails)
                    } else {
                        None
                    }
                } else {
                    None
                };
                let Some(dest) = branch else {
                    stream.restore(cp_if);
                    break;
                };
                let _ = stream.match_exact_token(&Token::Comma);
                dest.push(parse_sentence(stream)?);
            }
            if saw_face && !saw_win_lose {
                *check_face_only = true;
            }
        }

        // Attach "If you rolled doubles, ..." onto `RollDie` (rule 706.5).
        if let Some(VerbAst::RollDie { on_doubles, .. }) = sentence.verbs.last_mut() {
            let cp_dbl = stream.checkpoint();
            while stream.peek_token() == Some(&Token::Period) {
                stream.next();
            }
            if stream.match_word("if")
                && stream.match_word("you")
                && stream.match_word("rolled")
                && stream.match_word("doubles")
            {
                let _ = stream.match_exact_token(&Token::Comma);
                on_doubles.push(parse_sentence(stream)?);
            } else {
                stream.restore(cp_dbl);
            }
        }

        // Attach "If it's a <type> card, [you may] turn it face up." onto `RevealFaceDown` (rule 708.12).
        if let Some(VerbAst::RevealFaceDown {
            if_type, optional, ..
        }) = sentence.verbs.last_mut()
        {
            let cp_rev = stream.checkpoint();
            while stream.peek_token() == Some(&Token::Period) {
                stream.next();
            }
            if stream.match_word("if")
                && (stream.match_word("it's")
                    || (stream.match_word("it") && stream.match_word("is")))
                && (stream.match_word("a") || stream.match_word("an"))
                && let Some(ct) = stream
                    .peek_word()
                    .and_then(|w| crate::registry::parse_card_type(&w.to_lowercase()))
            {
                stream.next();
                if stream.match_word("card") {
                    let _ = stream.match_exact_token(&Token::Comma);
                    let is_opt = stream.match_word("you") && stream.match_word("may");
                    if stream.match_word("turn")
                        && stream.match_word("it")
                        && stream.match_word("face")
                        && stream.match_word("up")
                    {
                        *if_type = Some(ct);
                        *optional = is_opt;
                    } else {
                        stream.restore(cp_rev);
                    }
                } else {
                    stream.restore(cp_rev);
                }
            } else {
                stream.restore(cp_rev);
            }
        }

        sentences.push(sentence);
    }

    Ok(sentences)
}

pub(crate) fn parse_restrictions(
    stream: &mut TokenStream,
) -> Vec<mtg_ir::ability::ActivationRestriction> {
    let cp = stream.checkpoint();
    let mut restrictions = Vec::new();
    if stream.match_word("activate") {
        let _ = stream.match_word("this");
        let _ = stream.match_word("ability");
        if stream.match_word("only") {
            let mut matched_any = false;
            loop {
                let cp_as = stream.checkpoint();
                let as_instant = stream.match_word("as")
                    && stream.match_word("an")
                    && stream.match_word("instant");
                let as_sorcery = !as_instant && {
                    stream.restore(cp_as);
                    stream.match_word("as")
                        && stream.match_word("a")
                        && stream.match_word("sorcery")
                };
                if !as_instant
                    && !as_sorcery
                    && let Some(timing) = {
                        stream.restore(cp_as);
                        combat_timing::parse_combat_timing(stream)
                    }
                {
                    restrictions.push(mtg_ir::ability::ActivationRestriction::CombatTiming(timing));
                    matched_any = true;
                } else if as_instant {
                    restrictions.push(mtg_ir::ability::ActivationRestriction::AsInstant);
                    matched_any = true;
                } else if as_sorcery {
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

pub(crate) fn skip_regeneration_rider(stream: &mut TokenStream) -> bool {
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

    // 1. Check for "At the beginning of the next end step," and "of your next upkeep,"
    let cp_delayed = stream.checkpoint();
    if let Some((step, whose)) = match_next_step(stream) {
        let _ = stream.match_exact_token(&Token::Comma);
        let inner_sentence = parse_sentence(stream)?;
        let ability = TriggeredAbilityAst {
            trigger: TriggerAst::At { step, whose },
            effects: vec![inner_sentence],
            optional: false,
            intervening_if: None,
            limit: None,
        };
        verbs.push(VerbAst::CreateDelayedTrigger {
            ability: Box::new(ability),
            one_shot: true,
            // It waits for the first such step that happens, in whichever turn that is
            // (rule 614.10a).
            until_end_of_turn: false,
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

    // "This creature loses this ability and becomes an Aura enchantment with enchant creature."
    let cp_aura = stream.checkpoint();
    if stream.match_exact_token(&Token::SelfRef)
        && stream.match_word("loses")
        && stream.match_word("this")
        && stream.match_word("ability")
        && stream.match_word("and")
        && stream.match_word("becomes")
        && stream.match_word("an")
        && stream.match_word("aura")
        && stream.match_word("enchantment")
        && stream.match_word("with")
        && stream.match_word("enchant")
        && stream.match_word("creature")
    {
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(SentenceAst {
            verbs: vec![VerbAst::BecomeAura],
            for_each: None,
            where_x: None,
        });
    }
    stream.restore(cp_aura);

    // "Attach it to <target>."
    let cp_attach_it = stream.checkpoint();
    if stream.match_word("attach") && stream.match_word("it") && stream.match_word("to") {
        if let Ok(np) = parse_noun_phrase(stream) {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(SentenceAst {
                verbs: vec![VerbAst::Attach { target: np }],
                for_each: None,
                where_x: None,
            });
        }
    }
    stream.restore(cp_attach_it);

    // "You may pay <cost> to end this effect." (rule 116.2c)
    let cp_end = stream.checkpoint();
    if stream.match_word("you") && stream.match_word("may") && stream.match_word("pay") {
        if let Some(Token::Mana(mc)) = stream.peek_token().cloned() {
            stream.next();
            if stream.match_word("to")
                && stream.match_word("end")
                && stream.match_word("this")
                && stream.match_word("effect")
            {
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(SentenceAst {
                    verbs: vec![VerbAst::EndEffectFor {
                        cost: vec![CostAst::Mana(mc)],
                    }],
                    for_each: None,
                    where_x: None,
                });
            }
        }
    }
    stream.restore(cp_end);

    // A sentence that sends the excess damage to the creature's controller (rule 120.4a)
    let cp_excess = stream.checkpoint();
    let _ = stream.match_word("the");
    if stream.match_word("excess")
        && stream.match_word("damage")
        && ((stream.match_word("is") && stream.match_word("dealt")) || stream.match_word("goes"))
        && stream.match_word("to")
        && ((stream.match_word("that")
            && stream.match_word("creature's")
            && stream.match_word("controller"))
            || (stream.match_word("the")
                && stream.match_word("controller")
                && stream.match_word("of")
                && stream.match_word("that")
                && stream.match_word("creature")))
        && stream.match_word("instead")
    {
        return Ok(SentenceAst {
            verbs: vec![VerbAst::ExcessDamageToController],
            for_each: None,
            where_x: None,
        });
    }
    stream.restore(cp_excess);

    // "You may pay <cost>. If you do, <effect>." (rule 118.12)
    let cp_may_pay = stream.checkpoint();
    if stream.match_word("you") && stream.match_word("may") && stream.match_word("pay") {
        let cost = if let Some(Token::Mana(mc)) = stream.peek_token().cloned() {
            stream.next();
            Some(vec![CostAst::Mana(mc)])
        } else if let Ok(amount) = crate::grammar::object_phrase::parse_value(stream)
            && stream.match_word("life")
        {
            Some(vec![CostAst::PayLife(amount)])
        } else {
            None
        };
        if let Some(cost) = cost {
            let _ = stream.match_exact_token(&Token::Period);
            if stream.match_word("if") && stream.match_word("you") && stream.match_word("do") {
                let _ = stream.match_exact_token(&Token::Comma);
                let inner = parse_sentence(stream)?;
                if let Some(verb) = inner.verbs.into_iter().next() {
                    verbs.push(VerbAst::UnlessPays {
                        cost,
                        verb: Box::new(verb),
                        if_paid: true,
                    });
                    return Ok(SentenceAst {
                        verbs,
                        for_each: None,
                        where_x: None,
                    });
                }
            }
        }
    }
    stream.restore(cp_may_pay);

    // 3z. "You may pay <cost> any number of times." (rule 603.12a)
    let cp_any = stream.checkpoint();
    if stream.match_word("you") && stream.match_word("may") && stream.match_word("pay") {
        if let Some(Token::Mana(mc)) = stream.peek_token().cloned() {
            stream.next();
            if stream.match_word("any")
                && stream.match_word("number")
                && stream.match_word("of")
                && stream.match_word("times")
            {
                let _ = stream.match_exact_token(&Token::Period);
                verbs.push(VerbAst::PayAnyNumberOfTimes {
                    cost: vec![CostAst::Mana(mc)],
                });
                return Ok(SentenceAst {
                    verbs,
                    for_each: None,
                    where_x: None,
                });
            }
        }
    }
    stream.restore(cp_any);

    // 4. Check for "When you do, <effects>" and "When you pay this cost one or more times, ..."
    let cp_ref = stream.checkpoint();
    let reflexive_start = stream.match_word("when")
        && stream.match_word("you")
        && (stream.match_word("do")
            || (stream.match_word("pay")
                && stream.match_word("this")
                && stream.match_word("cost")
                && (stream.match_exact_token(&Token::Number(1)) || stream.match_word("one"))
                && stream.match_word("or")
                && stream.match_word("more")
                && stream.match_word("times")));
    if reflexive_start {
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

    // 4b. Check for "[Then] if <condition>, <sentence>"
    let cp_cond = stream.checkpoint();
    let _ = stream.match_word("then");
    if stream.match_word("if") {
        if let Ok(cond) = crate::grammar::condition::parse_condition(stream)
            && stream.match_exact_token(&Token::Comma)
        {
            let inner = parse_sentence(stream)?;
            let instead = stream.match_word("instead");
            verbs.push(VerbAst::Conditional {
                condition: cond,
                sentence: Box::new(inner),
                instead,
            });
            return Ok(SentenceAst {
                verbs,
                for_each: None,
                where_x: None,
            });
        }
    }
    stream.restore(cp_cond);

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
            } else if let Some(mana_ref) = parse_mana_cost_of_ref(stream) {
                vec![CostAst::ManaCostOf(Box::new(mana_ref))]
            } else {
                let amount = crate::grammar::object_phrase::parse_value(stream)?;
                if !stream.match_word("life") {
                    return Err(ParseError::Unparsed(stream.remaining_span()));
                }
                vec![CostAst::PayLife(amount)]
            };
            let verb = verbs.remove(0);
            verbs.push(VerbAst::UnlessPays {
                cost,
                verb: Box::new(verb),
                if_paid: false,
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
            if stream.match_word("creature")
                && stream.match_word("you")
                && stream.match_word("attacked")
                && stream.match_word("with")
                && stream.match_word("this")
                && stream.match_word("turn")
            {
                for_each = Some(ForEachAst::CreaturesAttackedThisTurn);
                continue;
            }
            stream.restore(cp_spells);
            let np = parse_noun_phrase(stream)?;
            for_each = Some(ForEachAst::Trailing(np));
            continue;
        }

        if stream.match_word("where") {
            if stream.match_exact_token(&Token::Variable('X')) && stream.match_word("is") {
                let cp_choose = stream.checkpoint();
                if stream.match_word("a")
                    && stream.match_word("number")
                    && stream.match_word("you")
                    && stream.match_word("choose")
                {
                    where_x = Some(ValueAst::ChosenX);
                    continue;
                }
                stream.restore(cp_choose);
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
    if stream.match_word("creature")
        && stream.match_word("you")
        && stream.match_word("attacked")
        && stream.match_word("with")
        && stream.match_word("this")
        && stream.match_word("turn")
    {
        return Ok(ValueAst::CreaturesAttackedThisTurn);
    }
    stream.restore(cp);
    Ok(ValueAst::Count(Box::new(parse_noun_phrase(stream)?)))
}

fn parse_mana_cost_of_ref(stream: &mut TokenStream) -> Option<NounPhraseAst> {
    let cp = stream.checkpoint();
    let head = if stream.match_exact_token(&Token::SelfRef) {
        let _ = stream.match_word("'s") || stream.match_word("s");
        Some(HeadNounAst::SelfToken)
    } else if stream.match_exact_token(&Token::GranterRef) {
        let _ = stream.match_word("'s") || stream.match_word("s");
        Some(HeadNounAst::GranterToken)
    } else if stream.match_word("its") {
        Some(HeadNounAst::Its)
    } else if stream.match_word("that") {
        if stream.match_word("spell's") {
            Some(HeadNounAst::ThatSpell)
        } else if stream.match_word("permanent's") {
            Some(HeadNounAst::ThatPermanent)
        } else if stream.match_word("creature's") {
            Some(HeadNounAst::ThatCreature)
        } else {
            None
        }
    } else {
        None
    };
    if let Some(head) = head
        && stream.match_word("mana")
        && stream.match_word("cost")
    {
        return Some(NounPhraseAst {
            determiner: None,
            adjectives: Vec::new(),
            head,
            qualifiers: Vec::new(),
        });
    }
    stream.restore(cp);
    None
}

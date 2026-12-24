pub mod behold_exchange;
pub mod clause;
pub mod combat_entry;
pub mod combat_timing;
pub mod counters;
pub mod exile_link;
pub mod foretold;
pub mod game_state;
pub mod grant;
pub mod keyword_actions;
pub mod library;
pub mod mana;
pub mod modern_actions;
pub mod pump;
pub mod scale_fight;
pub mod subject;
pub mod suspended;
pub mod token;
pub mod turn_structure;

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::effect::clause::{
    parse_verb_clause, parse_verb_clause_allowing_may, parse_verb_clause_for, verb_subject,
};
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value_expression};
use crate::grammar::stream::{AskedChoice, TokenStream};
use crate::grammar::trigger::parse_triggered_line;
use crate::tokenize::Token;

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

pub fn parse_sentences(stream: &mut TokenStream) -> Result<Vec<SentenceAst>, ParseError> {
    let mut sentences: Vec<SentenceAst> = Vec::new();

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

        if skip_unmodeled_regeneration_rider(stream) {
            if let Some(last) = sentences.last_mut()
                && let Some(VerbAst::Destroy {
                    cant_be_regenerated,
                    ..
                }) = last.verbs.last_mut()
            {
                *cant_be_regenerated = true;
            }
            continue;
        }

        let prev_pos = stream.checkpoint();
        let mut sentence = parse_sentence(stream)?;
        if stream.pos() == prev_pos {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }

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

        if let Some(VerbAst::ExileTopOfLibrary { .. }) = sentence.verbs.last() {
            let cp_play = stream.checkpoint();
            while stream.peek_token() == Some(&Token::Period) {
                stream.next();
            }
            if stream.match_word("you")
                && stream.match_word("may")
                && stream.match_word("play")
                && (stream.match_word("them") || stream.match_word("it"))
            {
                sentence.verbs.push(VerbAst::MayCastResult {
                    without_paying: false,
                });
            } else {
                stream.restore(cp_play);
            }
        }

        if let Some(VerbAst::DrawAndReveal {
            may_cast_one_free, ..
        }) = sentence.verbs.last_mut()
        {
            let cp_cast = stream.checkpoint();
            while stream.peek_token() == Some(&Token::Period) {
                stream.next();
            }
            if stream.match_word("you")
                && stream.match_word("may")
                && stream.match_word("cast")
                && (stream.match_word("one") || stream.match_exact_token(&Token::Number(1)))
                && stream.match_word("of")
                && stream.match_word("them")
                && stream.match_word("without")
                && stream.match_word("paying")
                && stream.match_word("its")
                && stream.match_word("mana")
                && stream.match_word("cost")
            {
                *may_cast_one_free = true;
            } else {
                stream.restore(cp_cast);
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
                } else if stream.match_word("once") {
                    let each_turn = (stream.match_word("each") || stream.match_word("a"))
                        && stream.match_word("turn");
                    restrictions.push(if each_turn {
                        mtg_ir::ability::ActivationRestriction::OncePerTurn
                    } else {
                        mtg_ir::ability::ActivationRestriction::OnlyOnce
                    });
                    matched_any = true;
                } else if stream.match_word("if")
                    && let Some(condition) = activation_condition(stream)
                {
                    restrictions.push(mtg_ir::ability::ActivationRestriction::OnlyIf(Box::new(
                        condition,
                    )));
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

fn activation_condition(stream: &mut TokenStream) -> Option<mtg_ir::trigger::Condition> {
    let condition = crate::grammar::condition::parse_condition(stream).ok()?;
    let ends = match stream.peek_token() {
        None | Some(Token::Period) => true,
        Some(Token::Word(word)) => {
            word == "and"
                && matches!(
                    stream.peek_at(1).map(|next| &next.token),
                    Some(Token::Word(next)) if next == "only"
                )
        }
        _ => false,
    };
    ends.then(|| {
        crate::lower::lower_condition(&condition, &mut crate::lower::LoweringContext::new()).ok()
    })
    .flatten()
}

pub(crate) fn skip_unmodeled_regeneration_rider(stream: &mut TokenStream) -> bool {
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

pub fn parse_sentence(stream: &mut TokenStream) -> Result<SentenceAst, ParseError> {
    parse_sentence_with_may(stream, false)
}

pub(crate) fn parse_sentence_allowing_may(
    stream: &mut TokenStream,
) -> Result<SentenceAst, ParseError> {
    parse_sentence_with_may(stream, true)
}

fn parse_sentence_with_may(
    stream: &mut TokenStream,
    allow_may: bool,
) -> Result<SentenceAst, ParseError> {
    let start = stream.open_sentence();
    let parsed = parse_open_sentence(stream, allow_may);
    let asked = stream.close_sentence(start);
    parsed.map(|mut sentence| {
        if let Some(asked) = asked {
            sentence.verbs.insert(
                0,
                match asked {
                    AskedChoice::Color => VerbAst::ChooseColor,
                    AskedChoice::Sector => VerbAst::ChooseSector,
                },
            );
        }
        sentence
    })
}

fn parse_open_sentence(
    stream: &mut TokenStream,
    allow_may: bool,
) -> Result<SentenceAst, ParseError> {
    let mut for_each: Option<ForEachAst> = None;
    let mut where_x: Option<ValueAst> = None;
    let mut verbs = Vec::new();

    if let Some(verb) = crate::grammar::keywords_among::parse_gain(stream) {
        return Ok(SentenceAst {
            verbs: vec![verb],
            for_each: None,
            where_x: None,
        });
    }

    let cp_delayed = stream.checkpoint();
    if let Some((step, whose)) = match_next_step(stream) {
        let _ = stream.match_exact_token(&Token::Comma);
        let inner_sentence = parse_sentence(stream)?;
        let ability = TriggeredAbilityAst::mandatory(
            TriggerAst::At { step, whose },
            vec![inner_sentence],
            None,
            None,
        );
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
    stream.restore(cp_delayed);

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
        let ability = TriggeredAbilityAst::mandatory(
            TriggerAst::When(EventPatternAst::ZoneChange {
                filter: that_np,
                from: Some(mtg_ir::zone::ZoneKind::Battlefield),
                to: None,
            }),
            vec![inner_sentence],
            None,
            None,
        );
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
    } else {
        stream.restore(cp_dur);
    }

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
            let ability = TriggeredAbilityAst::mandatory(
                TriggerAst::When(EventPatternAst::SpellCast {
                    filter,
                    caster: mtg_ir::trigger::PlayerFilter::You,
                    order: None,
                    from_zone: None,
                }),
                vec![inner_sentence],
                None,
                None,
            );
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

    if let Some(paid) = crate::grammar::keyword_cost::parse_may_pay_sentence(stream)? {
        verbs.extend(paid.verbs);
        return Ok(SentenceAst {
            verbs,
            for_each: None,
            where_x: None,
        });
    }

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
        let ability = TriggeredAbilityAst::mandatory(
            TriggerAst::When(EventPatternAst::AbilityActivated {
                filter: NounPhraseAst::self_ref(),
                not_mana: false,
            }),
            vec![inner_sentence],
            None,
            None,
        );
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

    if let Some(verb) = suspended::parse_may_play_exiled(stream) {
        return Ok(SentenceAst {
            verbs: vec![verb],
            for_each: None,
            where_x: None,
        });
    }
    if let Some(verb) = suspended::parse_may_play_those_cards(stream) {
        return Ok(SentenceAst {
            verbs: vec![verb],
            for_each: None,
            where_x: None,
        });
    }
    if let Some(verb) = foretold::parse_becomes_foretold(stream) {
        return Ok(SentenceAst {
            verbs: vec![verb],
            for_each: None,
            where_x: None,
        });
    }
    if suspended::parse_gains_suspend(stream) {
        return Ok(SentenceAst {
            verbs: vec![VerbAst::GainSuspend],
            for_each: None,
            where_x: None,
        });
    }

    let cp_cond = stream.checkpoint();
    let _ = stream.match_word("then");
    if stream.match_word("if") {
        if let Ok(cond) = crate::grammar::condition::parse_condition(stream)
            && stream.match_exact_token(&Token::Comma)
        {
            let leading = stream.match_word("instead");
            let inner = parse_sentence(stream)?;
            let instead = leading || stream.match_word("instead");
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

    if let Some(exile) = suspended::parse_exile_with_counters(stream) {
        verbs.extend(exile);
    } else {
        let verb = if allow_may {
            parse_verb_clause_allowing_may(stream)?
        } else {
            parse_verb_clause(stream)?
        };
        let repeats = modern_actions::parse_repeats(stream, &verb);
        verbs.extend(std::iter::repeat_n(verb, repeats));
    }

    if verbs.len() == 1 {
        let cp_unless = stream.checkpoint();
        let returned = crate::grammar::trigger::match_words(stream, &["unless", "you"])
            .then(|| crate::grammar::cost::parse_return_cost(stream))
            .flatten();
        if returned.is_none() {
            stream.restore(cp_unless);
        }
        if returned.is_some()
            || crate::grammar::trigger::match_words(stream, &["unless", "you", "pay"])
        {
            let cost = if let Some(returned) = returned {
                vec![returned]
            } else if let Some(Token::Mana(mc)) = stream.peek_token().cloned() {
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
                sentence: Box::new(SentenceAst {
                    verbs: vec![verb],
                    for_each: None,
                    where_x: None,
                }),
                if_paid: false,
            });
        } else {
            stream.restore(cp_unless);
            if stream.match_word("unless")
                && let Some(escaped) = crate::grammar::kicker::parse_cost_paid(stream)
            {
                let verb = verbs.remove(0);
                verbs.push(VerbAst::Conditional {
                    condition: ConditionAst::Not(Box::new(ConditionAst::WasCastFor(escaped))),
                    sentence: Box::new(SentenceAst {
                        verbs: vec![verb],
                        for_each: None,
                        where_x: None,
                    }),
                    instead: false,
                });
            } else {
                stream.restore(cp_unless);
            }
        }
    }

    loop {
        let cp_extra = stream.checkpoint();
        if matches!(verbs.last(), Some(VerbAst::Sacrifice { .. }))
            && stream.match_exact_token(&Token::Comma)
        {
            let _ = stream.match_word("and");
            if let Some(VerbAst::Sacrifice { player, .. }) = verbs.last().cloned()
                && let Ok(target) = parse_noun_phrase(stream)
            {
                verbs.push(VerbAst::Sacrifice { player, target });
                continue;
            }
        }
        stream.restore(cp_extra);

        let cp_and = stream.checkpoint();
        if !stream.match_word("and") {
            break;
        }
        let inherited = verbs.last().and_then(verb_subject);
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

    while stream.has_more() {
        if stream.peek_token() == Some(&Token::Period) {
            stream.next();
            break;
        }

        let cp = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Comma);

        if verbs
            .last()
            .is_some_and(keyword_actions::is_followed_by_then)
            && stream.match_word("then")
        {
            break;
        }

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
            if let Some(choice) = crate::grammar::vote::parse_vote_count(stream) {
                for_each = Some(ForEachAst::VotesFor(choice));
                continue;
            }
            if let Some(value) = crate::grammar::counted::parse_counted(stream) {
                for_each = Some(ForEachAst::Value(value));
                continue;
            }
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
    if let Some(choice) = crate::grammar::vote::parse_vote_count(stream) {
        return Ok(ValueAst::VotesFor(choice));
    }
    if let Some(value) = crate::grammar::counted::parse_counted(stream) {
        return Ok(value);
    }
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

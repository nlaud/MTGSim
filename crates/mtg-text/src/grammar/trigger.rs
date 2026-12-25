use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::condition::parse_condition;
use crate::grammar::cycling::parse_hand_event;
use crate::grammar::effect::{parse_sentence, parse_sentence_allowing_may};
use crate::grammar::keyword_events::parse_keyword_event;
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::stream::TokenStream;
use crate::grammar::transform::parse_transforms_event;
use crate::tokenize::Token;

pub(crate) fn parse_damage_target_filter(
    stream: &mut TokenStream,
) -> mtg_ir::trigger::DamageTargetFilter {
    use mtg_ir::trigger::{DamageTargetFilter, PlayerFilter};
    if !stream.match_word("to") {
        return DamageTargetFilter::Any;
    }
    if stream.match_word("you") {
        return DamageTargetFilter::Player(PlayerFilter::You);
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

pub(crate) fn match_words(stream: &mut TokenStream, words: &[&str]) -> bool {
    let cp = stream.checkpoint();
    for w in words {
        if !stream.match_word(w) {
            stream.restore(cp);
            return false;
        }
    }
    true
}

fn haunted_creature_dies(stream: &mut TokenStream) -> Option<EventPatternAst> {
    let start = stream.checkpoint();
    if match_words(stream, &["the", "creature"])
        && (stream.match_exact_token(&Token::SelfRef)
            || stream.match_word("it")
            || match_words(stream, &["this", "card"]))
        && match_words(stream, &["haunts", "dies"])
    {
        return Some(EventPatternAst::Dies {
            filter: NounPhraseAst {
                determiner: None,
                adjectives: Vec::new(),
                head: HeadNounAst::Permanent,
                qualifiers: vec![QualifierAst::HauntedBySource],
            },
        });
    }
    stream.restore(start);
    None
}

pub(crate) fn parse_phasing_event(
    stream: &mut TokenStream,
    filter: NounPhraseAst,
) -> Option<EventPatternAst> {
    let cp = stream.checkpoint();
    if stream.match_word("phases") || stream.match_word("phase") {
        if stream.match_word("in") {
            return Some(EventPatternAst::PhasesIn { filter });
        }
        if stream.match_word("out") {
            return Some(EventPatternAst::PhasesOut { filter });
        }
    }
    stream.restore(cp);
    None
}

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

fn parse_state_trigger_head(stream: &mut TokenStream) -> Option<TriggerAst> {
    let cp = stream.checkpoint();
    if stream.match_word("when") || stream.match_word("whenever") {
        if matches!(stream.peek_word(), Some("you")) {
            if let Ok(cond) = parse_condition(stream) {
                if matches!(
                    cond,
                    ConditionAst::ControlCount { .. } | ConditionAst::LifeTotal { .. }
                ) && stream.peek_token() == Some(&Token::Comma)
                {
                    return Some(TriggerAst::State(cond));
                }
            }
        }
    }
    stream.restore(cp);
    None
}

fn skip_unattached_from(stream: &mut TokenStream) {
    let cp = stream.checkpoint();
    if stream.match_word("from") && parse_noun_phrase(stream).is_ok() {
        return;
    }
    stream.restore(cp);
}

fn step_of_a_player(
    stream: &mut TokenStream,
) -> Option<(mtg_ir::trigger::StepPattern, mtg_ir::trigger::PlayerFilter)> {
    use mtg_ir::trigger::{PlayerFilter, StepPattern};
    let start = stream.checkpoint();
    let whose = if stream.match_word("each") {
        if stream.match_word("opponent's") {
            PlayerFilter::Opponent
        } else {
            let _ = stream.match_word("player's");
            PlayerFilter::Any
        }
    } else if stream.match_word("enchanted")
        && (stream.match_word("player's") || stream.match_word("opponent's"))
    {
        PlayerFilter::Enchanted
    } else {
        stream.restore(start);
        return None;
    };
    let step = if stream.match_word("upkeep") {
        Some(StepPattern::BeginningOfUpkeep)
    } else if stream.match_word("draw") && stream.match_word("step") {
        Some(StepPattern::BeginningOfDraw)
    } else if stream.match_word("end") && stream.match_word("step") {
        Some(StepPattern::BeginningOfEndStep)
    } else {
        None
    };
    if step.is_none() {
        stream.restore(start);
    }
    Some((step?, whose))
}

fn parse_loses_game_head(stream: &mut TokenStream) -> Option<TriggerAst> {
    use mtg_ir::trigger::PlayerFilter;
    let cp = stream.checkpoint();
    if stream.match_word("when") || stream.match_word("whenever") {
        let player = if stream.match_word("a") && stream.match_word("player") {
            Some(PlayerFilter::Any)
        } else if stream.match_word("an") && stream.match_word("opponent") {
            Some(PlayerFilter::Opponent)
        } else if stream.match_word("you") {
            Some(PlayerFilter::You)
        } else {
            None
        };
        if let Some(player) = player
            && (stream.match_word("lose") || stream.match_word("loses"))
            && stream.match_word("the")
            && stream.match_word("game")
        {
            return Some(TriggerAst::When(EventPatternAst::LosesGame { player }));
        }
    }
    stream.restore(cp);
    None
}
fn attempt(stream: &mut TokenStream, f: impl FnOnce(&mut TokenStream) -> bool) -> bool {
    let cp = stream.checkpoint();
    if f(stream) {
        true
    } else {
        stream.restore(cp);
        false
    }
}

fn class_level_trigger(stream: &mut TokenStream) -> Option<u32> {
    let cp = stream.checkpoint();
    if stream.match_word("becomes") && stream.match_word("level") {
        if let Some(Token::Number(n)) = stream.peek_token().cloned() {
            stream.next();
            return u32::try_from(n).ok();
        }
    }
    stream.restore(cp);
    None
}

pub(crate) fn match_put_into_graveyard_from_battlefield(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    if (stream.match_word("is") || stream.match_word("are"))
        && stream.match_word("put")
        && stream.match_word("into")
        && (stream.match_word("a") || stream.match_word("your"))
        && stream.match_word("graveyard")
        && stream.match_word("from")
        && stream.match_word("the")
        && stream.match_word("battlefield")
    {
        return true;
    }
    stream.restore(cp);
    false
}

fn parse_counter_removed_in_exile(stream: &mut TokenStream) -> Option<EventPatternAst> {
    let last = match_words(stream, &["the", "last"]);
    if !(last || stream.match_word("a")) {
        return None;
    }
    let counter = crate::grammar::object_phrase::parse_counter_kind(stream);
    let removed = match_words(stream, &["counter", "is", "removed", "from"])
        && stream.match_exact_token(&Token::SelfRef);
    let in_exile = match_words(stream, &["while", "it's", "exiled"]);
    (counter.is_some() && removed && in_exile).then(|| EventPatternAst::CounterRemoved {
        last,
        filter: NounPhraseAst::self_ref(),
        counter,
        in_exile,
    })
}

fn championed_with_source(stream: &mut TokenStream) -> Option<EventPatternAst> {
    let start = stream.checkpoint();
    if let Ok(filter) = parse_noun_phrase(stream)
        && match_words(stream, &["is", "championed", "with"])
        && stream.match_exact_token(&Token::SelfRef)
    {
        return Some(EventPatternAst::Championed { filter });
    }
    stream.restore(start);
    None
}

fn parse_counter_put_event(stream: &mut TokenStream) -> Option<EventPatternAst> {
    let cp = stream.checkpoint();
    if let Some(event) = parse_counter_removed_in_exile(stream) {
        return Some(event);
    }
    stream.restore(cp);
    let mut nth = None;
    let plural = if (stream.match_word("one") || stream.match_exact_token(&Token::Number(1)))
        && stream.match_word("or")
        && stream.match_word("more")
    {
        true
    } else if stream.match_word("a") || stream.match_word("an") {
        false
    } else if stream.match_word("the") {
        let ordinal = [
            ("second", 2),
            ("third", 3),
            ("fourth", 4),
            ("fifth", 5),
            ("sixth", 6),
        ]
        .into_iter()
        .find(|(word, _)| stream.match_word(word));
        let Some((_, n)) = ordinal else {
            stream.restore(cp);
            return None;
        };
        nth = Some(n);
        false
    } else {
        stream.restore(cp);
        return None;
    };
    let counter = crate::grammar::object_phrase::parse_counter_kind(stream);
    let counters_word = if plural {
        stream.match_word("counters")
    } else {
        stream.match_word("counter")
    };
    let is_put = stream.match_word(if plural { "are" } else { "is" })
        && stream.match_word("put")
        && stream.match_word("on");
    if counter.is_none() || !counters_word || !is_put {
        stream.restore(cp);
        return None;
    }
    let Ok(filter) = parse_noun_phrase(stream) else {
        stream.restore(cp);
        return None;
    };
    Some(EventPatternAst::CounterAdded {
        filter,
        counter,
        nth,
    })
}

pub(crate) fn parse_trigger_head(
    stream: &mut TokenStream,
    require_trailing_comma: bool,
) -> Result<Option<(TriggerAst, Option<ConditionAst>)>, ParseError> {
    let Some(first_word) = stream.peek_word().map(|w| w.to_lowercase()) else {
        return Ok(None);
    };

    let state_trigger = parse_state_trigger_head(stream).or_else(|| parse_loses_game_head(stream));
    let first_word = if state_trigger.is_some() {
        "@state".to_string()
    } else {
        first_word
    };

    let trigger = match first_word.as_str() {
        "@state" => state_trigger.expect("state trigger"),
        "when" => {
            stream.next();
            let cp_unlock = stream.checkpoint();
            let mut unlock_trigger = None;
            if stream.match_word("you") {
                let fully = stream.match_word("fully");
                if stream.match_word("unlock")
                    && (stream.match_exact_token(&Token::SelfRef)
                        || (stream.match_word("this") && stream.match_word("door")))
                {
                    unlock_trigger = Some(TriggerAst::When(EventPatternAst::UnlocksDoor { fully }));
                }
            }
            if unlock_trigger.is_none() {
                stream.restore(cp_unlock);
            }
            let cast_self = attempt(stream, |s| {
                s.match_word("you") && s.match_word("cast") && s.match_exact_token(&Token::SelfRef)
            });
            let cp_control = stream.checkpoint();
            if let Some(trigger) = unlock_trigger {
                trigger
            } else if let Some((event, _)) = parse_hand_event(stream)? {
                let dies = attempt(stream, |s| {
                    match_words(s, &["and", "when"])
                        && s.match_exact_token(&Token::SelfRef)
                        && s.match_word("dies")
                });
                TriggerAst::When(if dies {
                    EventPatternAst::AnyOf(vec![
                        event,
                        EventPatternAst::Dies {
                            filter: NounPhraseAst::self_ref(),
                        },
                    ])
                } else {
                    event
                })
            } else if cast_self {
                TriggerAst::When(EventPatternAst::SpellCast {
                    filter: NounPhraseAst::self_ref(),
                    caster: mtg_ir::trigger::PlayerFilter::You,
                    order: None,
                    from_zone: None,
                })
            } else if let Some(pattern) = parse_counter_put_event(stream)
                .or_else(|| crate::grammar::keyword_events::parse_own_sacrifice(stream))
            {
                TriggerAst::When(pattern)
            } else if stream.match_word("you")
                && stream.match_word("lose")
                && stream.match_word("control")
                && stream.match_word("of")
                && let Ok(np) = parse_noun_phrase(stream)
            {
                TriggerAst::When(EventPatternAst::ControlLost { filter: np })
            } else {
                stream.restore(cp_control);
                if let Some(dies) = haunted_creature_dies(stream) {
                    TriggerAst::When(dies)
                } else if let Some(championed) = championed_with_source(stream) {
                    TriggerAst::When(championed)
                } else if stream.match_exact_token(&Token::SelfRef) {
                    if let Some(level) = class_level_trigger(stream) {
                        TriggerAst::When(EventPatternAst::ClassLevelUp { level: Some(level) })
                    } else if stream.match_word("enters") {
                        let _ = stream.match_word("the");
                        let _ = stream.match_word("battlefield");
                        let enters = EventPatternAst::ZoneChange {
                            filter: NounPhraseAst::self_ref(),
                            from: None,
                            to: Some(mtg_ir::zone::ZoneKind::Battlefield),
                        };
                        TriggerAst::When(
                            match attempt(stream, |s| s.match_word("or"))
                                .then(|| haunted_creature_dies(stream))
                                .flatten()
                            {
                                Some(dies) => EventPatternAst::AnyOf(vec![enters, dies]),
                                None => enters,
                            },
                        )
                    } else if let Some(event) =
                        parse_keyword_event(stream, &NounPhraseAst::self_ref())
                    {
                        TriggerAst::When(event)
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
                    } else if match_put_into_graveyard_from_battlefield(stream) {
                        TriggerAst::When(EventPatternAst::ZoneChange {
                            filter: NounPhraseAst::self_ref(),
                            from: Some(mtg_ir::zone::ZoneKind::Battlefield),
                            to: Some(mtg_ir::zone::ZoneKind::Graveyard),
                        })
                    } else if stream.match_word("is") && stream.match_word("defeated") {
                        TriggerAst::When(EventPatternAst::BattleDefeated {
                            filter: NounPhraseAst::self_ref(),
                        })
                    } else if stream.match_word("mutates") {
                        TriggerAst::When(EventPatternAst::Mutates {
                            filter: NounPhraseAst::self_ref(),
                        })
                    } else if stream.match_word("becomes") && stream.match_word("monstrous") {
                        TriggerAst::When(EventPatternAst::BecomesMonstrous {
                            filter: NounPhraseAst::self_ref(),
                        })
                    } else if stream.match_word("turned")
                        && stream.match_word("face")
                        && stream.match_word("up")
                    {
                        TriggerAst::When(EventPatternAst::TurnedFaceUp {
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
        }
        "whenever" => {
            stream.next();
            let Some((pattern, one_or_more)) = parse_whenever_body(stream)? else {
                return Ok(None);
            };
            let mut patterns = vec![pattern];
            loop {
                let cp_or = stream.checkpoint();
                if stream.match_word("or") && stream.match_word("whenever") {
                    if let Some((next_pat, _)) = parse_whenever_body(stream)? {
                        patterns.push(next_pat);
                        continue;
                    }
                }
                stream.restore(cp_or);
                break;
            }
            let pattern = if patterns.len() == 1 {
                patterns.pop().unwrap()
            } else {
                EventPatternAst::AnyOf(patterns)
            };
            TriggerAst::Whenever {
                pattern,
                one_or_more,
            }
        }
        "at" => {
            stream.next();
            let cp_at = stream.checkpoint();
            let at_beginning = stream.match_word("the")
                && stream.match_word("beginning")
                && stream.match_word("of");
            if !at_beginning {
                stream.restore(cp_at);
            }
            if at_beginning {
                if let Some((step, whose)) = step_of_a_player(stream) {
                    TriggerAst::At { step, whose }
                } else if stream.match_word("your") {
                    if stream.match_word("upkeep") {
                        TriggerAst::At {
                            step: mtg_ir::trigger::StepPattern::BeginningOfUpkeep,
                            whose: mtg_ir::trigger::PlayerFilter::You,
                        }
                    } else if stream.match_word("draw") && stream.match_word("step") {
                        TriggerAst::At {
                            step: mtg_ir::trigger::StepPattern::BeginningOfDraw,
                            whose: mtg_ir::trigger::PlayerFilter::You,
                        }
                    } else if stream.match_word("end") && stream.match_word("step") {
                        TriggerAst::At {
                            step: mtg_ir::trigger::StepPattern::BeginningOfEndStep,
                            whose: mtg_ir::trigger::PlayerFilter::You,
                        }
                    } else if stream.match_word("draw") && stream.match_word("step") {
                        TriggerAst::At {
                            step: mtg_ir::trigger::StepPattern::BeginningOfDraw,
                            whose: mtg_ir::trigger::PlayerFilter::You,
                        }
                    } else if stream.match_word("precombat")
                        && stream.match_word("main")
                        && stream.match_word("phase")
                    {
                        TriggerAst::At {
                            step: mtg_ir::trigger::StepPattern::BeginningOfPreCombatMain,
                            whose: mtg_ir::trigger::PlayerFilter::You,
                        }
                    } else if stream.match_word("postcombat")
                        && stream.match_word("main")
                        && stream.match_word("phase")
                    {
                        TriggerAst::At {
                            step: mtg_ir::trigger::StepPattern::BeginningOfPostCombatMain,
                            whose: mtg_ir::trigger::PlayerFilter::You,
                        }
                    } else if let Some(second) = {
                        let cp_ord = stream.checkpoint();
                        let ordinal = if stream.match_word("first") {
                            Some(false)
                        } else if stream.match_word("second") {
                            Some(true)
                        } else {
                            None
                        };
                        if ordinal.is_some()
                            && stream.match_word("main")
                            && stream.match_word("phase")
                        {
                            ordinal
                        } else {
                            stream.restore(cp_ord);
                            None
                        }
                    } {
                        TriggerAst::At {
                            step: if second {
                                mtg_ir::trigger::StepPattern::BeginningOfSecondMain
                            } else {
                                mtg_ir::trigger::StepPattern::BeginningOfFirstMain
                            },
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
            } else if stream.match_word("end")
                && stream.match_word("of")
                && stream.match_word("turn")
            {
                TriggerAst::At {
                    step: mtg_ir::trigger::StepPattern::BeginningOfEndStep,
                    whose: mtg_ir::trigger::PlayerFilter::Any,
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

    let has_comma = stream.match_exact_token(&Token::Comma);
    if require_trailing_comma && !has_comma {
        return Ok(None);
    }

    let mut intervening_if = None;
    if has_comma && stream.match_word("if") {
        intervening_if = Some(parse_condition(stream)?);
        let _ = stream.match_exact_token(&Token::Comma);
    }

    Ok(Some((trigger, intervening_if)))
}

pub(crate) fn parse_triggered_body(
    stream: &mut TokenStream,
    trigger: TriggerAst,
    intervening_if: Option<ConditionAst>,
) -> Result<AbilityAst, ParseError> {
    enum TriggerOptionality {
        Mandatory,
        YouMayConsumed,
        SubjectMayPending,
    }

    let cp_opt = stream.checkpoint();
    let optionality = if stream.match_word("you") && stream.match_word("may") {
        let cp_pay = stream.checkpoint();
        let is_repeat_pay =
            stream.match_word("pay") && matches!(stream.peek_token(), Some(Token::Mana(_))) && {
                stream.next();
                stream.match_word("any")
                    && stream.match_word("number")
                    && stream.match_word("of")
                    && stream.match_word("times")
            };
        stream.restore(cp_pay);
        if is_repeat_pay
            || crate::grammar::effect::suspended::plays_the_exiled_card(stream)
            || crate::grammar::keyword_cost::is_payment(stream)
        {
            stream.restore(cp_opt);
            TriggerOptionality::Mandatory
        } else {
            TriggerOptionality::YouMayConsumed
        }
    } else {
        let cp_sub = stream.checkpoint();
        let (_sub, has_sub) = crate::grammar::effect::subject::try_parse_subject(stream);
        if has_sub && stream.peek_word() == Some("may") {
            stream.restore(cp_sub);
            TriggerOptionality::SubjectMayPending
        } else {
            stream.restore(cp_opt);
            TriggerOptionality::Mandatory
        }
    };

    let mut mandatory_sentences = Vec::new();
    let mut optional_sentence: Option<SentenceAst> = None;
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

        let cp_limit = stream.checkpoint();
        if stream.match_word("this")
            && stream.match_word("ability")
            && stream.match_word("triggers")
            && stream.match_word("only")
            && stream.match_word("once")
            && stream.match_word("each")
            && stream.match_word("turn")
        {
            limit = Some(match limit {
                Some(mtg_ir::trigger::TriggerLimit::CantBeCountered)
                | Some(mtg_ir::trigger::TriggerLimit::OnceEachTurnAndCantBeCountered) => {
                    mtg_ir::trigger::TriggerLimit::OnceEachTurnAndCantBeCountered
                }
                _ => mtg_ir::trigger::TriggerLimit::OnceEachTurn,
            });
            let _ = stream.match_exact_token(&Token::Period);
            continue;
        }
        stream.restore(cp_limit);

        let cp_cant = stream.checkpoint();
        if stream.match_word("this")
            && stream.match_word("ability")
            && (stream.match_word("can't") || stream.match_word("cannot"))
            && stream.match_word("be")
            && stream.match_word("countered")
        {
            limit = Some(match limit {
                Some(mtg_ir::trigger::TriggerLimit::OnceEachTurn)
                | Some(mtg_ir::trigger::TriggerLimit::OnceEachTurnAndCantBeCountered) => {
                    mtg_ir::trigger::TriggerLimit::OnceEachTurnAndCantBeCountered
                }
                _ => mtg_ir::trigger::TriggerLimit::CantBeCountered,
            });
            let _ = stream.match_exact_token(&Token::Period);
            continue;
        }
        stream.restore(cp_cant);

        let follows_choice = optional_sentence.is_some()
            && match_words(stream, &["if", "you", "do"])
            && stream.match_exact_token(&Token::Comma);
        let prev = stream.checkpoint();
        let subject_may_pending = matches!(optionality, TriggerOptionality::SubjectMayPending)
            && optional_sentence.is_none();
        let sentence = if subject_may_pending {
            parse_sentence_allowing_may(stream)?
        } else {
            parse_sentence(stream)?
        };
        if stream.pos() == prev {
            break;
        }
        match optionality {
            TriggerOptionality::Mandatory => mandatory_sentences.push(sentence),
            TriggerOptionality::YouMayConsumed | TriggerOptionality::SubjectMayPending => {
                if let Some(chosen) = optional_sentence
                    .as_mut()
                    .filter(|chosen| searched_if_you_do(chosen, follows_choice, &sentence))
                {
                    chosen.verbs.extend(sentence.verbs);
                } else if optional_sentence.replace(sentence).is_some() {
                    return Err(ParseError::Unparsed(
                        "\"may\" over several sentences".to_string(),
                    ));
                }
            }
        }
    }

    let ability = match optionality {
        TriggerOptionality::Mandatory => {
            if mandatory_sentences.is_empty() {
                return Err(ParseError::Unparsed(stream.remaining_span()));
            }
            TriggeredAbilityAst::mandatory(trigger, mandatory_sentences, intervening_if, limit)
        }
        TriggerOptionality::YouMayConsumed | TriggerOptionality::SubjectMayPending => {
            let Some(sentence) = optional_sentence else {
                return Err(ParseError::Unparsed(stream.remaining_span()));
            };
            TriggeredAbilityAst::optional(trigger, sentence, intervening_if, limit)
        }
    };

    Ok(AbilityAst::Triggered(ability))
}

fn searched_if_you_do(chosen: &SentenceAst, follows_choice: bool, next: &SentenceAst) -> bool {
    let plain = |sentence: &SentenceAst| sentence.for_each.is_none() && sentence.where_x.is_none();
    follows_choice
        && plain(chosen)
        && plain(next)
        && matches!(chosen.verbs.first(), Some(VerbAst::SearchLibrary { .. }))
}

pub fn parse_triggered_line(stream: &mut TokenStream) -> Result<Option<AbilityAst>, ParseError> {
    if let Some(ability) = first_time_each_turn(stream) {
        return Ok(Some(ability));
    }
    let Some((trigger, intervening_if)) = parse_trigger_head(stream, true)? else {
        return Ok(None);
    };
    let ability = parse_triggered_body(stream, trigger, intervening_if)?;
    Ok(Some(split_cycle_and_dies(ability)))
}

fn first_time_each_turn(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    let ability = self_event_once_each_turn(stream);
    if ability.is_none() {
        stream.restore(start);
    }
    ability
}

fn self_event_once_each_turn(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    if !stream.match_word("whenever") || !stream.match_exact_token(&Token::SelfRef) {
        return None;
    }
    stream.restore(start);
    let (trigger, None) = parse_trigger_head(stream, false).ok()?? else {
        return None;
    };
    let first = match_words(stream, &["for", "the", "first", "time", "each", "turn"])
        && stream.match_exact_token(&Token::Comma)
        && stream.peek_word() != Some("if");
    if !first {
        return None;
    }
    let AbilityAst::Triggered(mut ability) = parse_triggered_body(stream, trigger, None).ok()?
    else {
        return None;
    };
    if ability.limit.is_some() {
        return None;
    }
    ability.limit = Some(mtg_ir::trigger::TriggerLimit::OnceEachTurn);
    Some(AbilityAst::Triggered(ability))
}

fn split_cycle_and_dies(ability: AbilityAst) -> AbilityAst {
    let AbilityAst::Triggered(triggered) = &ability else {
        return ability;
    };
    let TriggerAst::When(EventPatternAst::AnyOf(events)) = &triggered.trigger else {
        return ability;
    };
    if !matches!(
        events.as_slice(),
        [EventPatternAst::Cycle { .. }, EventPatternAst::Dies { .. }]
    ) {
        return ability;
    }
    AbilityAst::Multiple(
        events
            .iter()
            .map(|event| {
                AbilityAst::Triggered(TriggeredAbilityAst {
                    trigger: TriggerAst::When(event.clone()),
                    ..triggered.clone()
                })
            })
            .collect(),
    )
}

fn parse_whenever_body(
    stream: &mut TokenStream,
) -> Result<Option<(EventPatternAst, bool)>, ParseError> {
    if let Some(pattern) = parse_counter_put_event(stream) {
        return Ok(Some((pattern, false)));
    }
    if let Some(event) = parse_hand_event(stream)? {
        return Ok(Some(event));
    }
    let one_or_more = {
        let cp_oom = stream.checkpoint();
        let is_one = stream.match_word("one") || stream.match_exact_token(&Token::Number(1));
        if is_one && stream.match_word("or") && stream.match_word("more") {
            true
        } else {
            stream.restore(cp_oom);
            false
        }
    };

    if let Some(event) = crate::grammar::daybound::day_night_changes(stream) {
        return Ok(Some((event, one_or_more)));
    }

    let cp_prevented = stream.checkpoint();
    if stream.match_word("damage")
        && stream.match_word("that")
        && stream.match_word("would")
        && stream.match_word("be")
        && stream.match_word("dealt")
    {
        let target = parse_damage_target_filter(stream);
        if stream.match_word("is") && stream.match_word("prevented") {
            return Ok(Some((EventPatternAst::DamagePrevented { target }, false)));
        }
    }
    stream.restore(cp_prevented);

    let names_only_itself = attempt(stream, |s| {
        s.match_exact_token(&Token::SelfRef) && !match_words(s, &["or", "equipped", "creature"])
    });
    let pattern = if names_only_itself {
        if let Some(event) = parse_keyword_event(stream, &NounPhraseAst::self_ref()) {
            event
        } else if stream.match_word("attacks") {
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
        } else if let Some(event) = parse_phasing_event(stream, NounPhraseAst::self_ref()) {
            event
        } else if stream.match_word("mutates") {
            EventPatternAst::Mutates {
                filter: NounPhraseAst::self_ref(),
            }
        } else if stream.match_word("blocks") {
            let cp_attacker = stream.checkpoint();
            let attacker = match parse_noun_phrase(stream) {
                Ok(np) => Some(np),
                Err(_) => {
                    stream.restore(cp_attacker);
                    None
                }
            };
            EventPatternAst::Blocks {
                blocker: NounPhraseAst::self_ref(),
                attacker,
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
        } else if attempt(stream, |s| match_words(s, &["becomes", "crewed"])) {
            EventPatternAst::Crew {
                vehicle: NounPhraseAst::self_ref(),
            }
        } else if stream.match_word("becomes") {
            if stream.match_word("blocked") {
                let mut count = None;
                let blocker = if stream.match_word("by") {
                    let cp_count = stream.checkpoint();
                    let exactly = stream.match_word("exactly");
                    if let Some(Token::Number(n)) = stream.peek_token().cloned()
                        && let Ok(min) = u32::try_from(n)
                    {
                        stream.next();
                        if exactly {
                            count = Some(mtg_ir::trigger::BlockerCount {
                                min,
                                max: Some(min),
                            });
                        } else if stream.match_word("or") && stream.match_word("more") {
                            count = Some(mtg_ir::trigger::BlockerCount { min, max: None });
                        }
                        if count.is_some() && stream.match_word("creatures")
                            || count.is_some() && stream.match_word("creature")
                        {
                            None
                        } else {
                            count = None;
                            stream.restore(cp_count);
                            parse_noun_phrase(stream).ok()
                        }
                    } else {
                        stream.restore(cp_count);
                        parse_noun_phrase(stream).ok()
                    }
                } else {
                    None
                };
                EventPatternAst::BecomesBlocked {
                    attacker: NounPhraseAst::self_ref(),
                    blocker,
                    count,
                }
            } else if stream.match_word("tapped") {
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
                skip_unattached_from(stream);
                EventPatternAst::Unattached {
                    attachment: NounPhraseAst::self_ref(),
                }
            } else if stream.match_word("monstrous") {
                EventPatternAst::BecomesMonstrous {
                    filter: NounPhraseAst::self_ref(),
                }
            } else {
                return Ok(None);
            }
        } else if stream.match_word("is") {
            if stream.match_word("dealt") {
                let excess_only = stream.match_word("excess");
                let combat_only = stream.match_word("combat");
                if !stream.match_word("damage") {
                    return Ok(None);
                }
                EventPatternAst::DealtDamage {
                    target: NounPhraseAst::self_ref(),
                    combat_only,
                    excess_only,
                }
            } else if stream.match_word("exiled") {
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
            parse_transforms_event(stream, NounPhraseAst::self_ref())?
        } else if stream.match_word("explores") {
            EventPatternAst::Explore {
                filter: NounPhraseAst::self_ref(),
            }
        } else if attempt(stream, |s| match_words(s, &["mentors", "a", "creature"])) {
            EventPatternAst::Mentors {
                filter: NounPhraseAst::self_ref(),
            }
        } else if attempt(stream, |s| match_words(s, &["crews", "a", "vehicle"])) {
            EventPatternAst::Crews {
                creature: NounPhraseAst::self_ref(),
                saddles: false,
            }
        } else if attempt(stream, |s| match_words(s, &["saddles", "a", "mount"])) {
            EventPatternAst::Crews {
                creature: NounPhraseAst::self_ref(),
                saddles: true,
            }
        } else if stream.match_word("connives") {
            EventPatternAst::Connive {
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
    } else if match_words(stream, &["you're"]) || match_words(stream, &["you", "are"]) {
        if stream.match_word("attacked") {
            EventPatternAst::AttackDeclared {
                attacker: mtg_ir::trigger::PlayerFilter::Any,
                defender: Some(mtg_ir::trigger::PlayerFilter::You),
            }
        } else {
            return Ok(None);
        }
    } else if match_words(stream, &["a", "player", "is", "attacked"]) {
        EventPatternAst::AttackDeclared {
            attacker: mtg_ir::trigger::PlayerFilter::Any,
            defender: Some(mtg_ir::trigger::PlayerFilter::Any),
        }
    } else if stream.match_word("you") {
        if stream.match_word("attack") {
            let defender = if stream.match_word("an") && stream.match_word("opponent") {
                Some(mtg_ir::trigger::PlayerFilter::Opponent)
            } else if stream.match_word("a") && stream.match_word("player") {
                Some(mtg_ir::trigger::PlayerFilter::Any)
            } else {
                None
            };
            EventPatternAst::AttackDeclared {
                attacker: mtg_ir::trigger::PlayerFilter::You,
                defender,
            }
        } else if stream.match_word("cast") {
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
                let cp_zone = stream.checkpoint();
                if stream.match_word("your") && stream.match_word("graveyard") {
                    from_zone = Some(mtg_ir::zone::ZoneKind::Graveyard);
                } else {
                    stream.restore(cp_zone);
                    if (stream.match_word("your") || stream.match_word("the"))
                        && stream.match_word("command")
                        && stream.match_word("zone")
                    {
                        from_zone = Some(mtg_ir::zone::ZoneKind::Command);
                    } else {
                        stream.restore(cp_zone);
                        if stream.match_word("exile") {
                            from_zone = Some(mtg_ir::zone::ZoneKind::Exile);
                        } else {
                            stream.restore(cp_fz);
                        }
                    }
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
        } else if stream.match_word("exert") {
            EventPatternAst::Exert {
                filter: parse_noun_phrase(stream)?,
                as_it_attacks: false,
            }
        } else if attempt(stream, |s| {
            (s.match_word("flip") || s.match_word("flips"))
                && s.match_word("a")
                && s.match_word("coin")
        }) {
            EventPatternAst::FlipsCoin {
                player: mtg_ir::trigger::PlayerFilter::You,
            }
        } else if attempt(stream, |s| {
            (s.match_word("win") || s.match_word("wins"))
                && s.match_word("a")
                && s.match_word("coin")
                && s.match_word("flip")
        }) {
            EventPatternAst::WinsCoinFlip {
                player: mtg_ir::trigger::PlayerFilter::You,
            }
        } else if attempt(stream, |s| {
            (s.match_word("lose") || s.match_word("loses"))
                && s.match_word("a")
                && s.match_word("coin")
                && s.match_word("flip")
        }) {
            EventPatternAst::LosesCoinFlip {
                player: mtg_ir::trigger::PlayerFilter::You,
            }
        } else if attempt(stream, |s| {
            (s.match_word("roll") || s.match_word("rolls"))
                && s.match_word("to")
                && s.match_word("visit")
        }) {
            let _ = stream.match_word("your");
            let _ = stream.match_word("attractions");
            EventPatternAst::RollsToVisit {
                player: mtg_ir::trigger::PlayerFilter::You,
                numbers: mtg_ir::trigger::VisitNumbers::Any,
            }
        } else if stream.match_word("roll") || stream.match_word("rolls") {
            let cp_die = stream.checkpoint();
            if stream.match_word("a") && stream.match_word("die") {
                EventPatternAst::RollsDie {
                    player: mtg_ir::trigger::PlayerFilter::You,
                    result: None,
                }
            } else {
                stream.restore(cp_die);
                if stream.match_word("one")
                    && stream.match_word("or")
                    && stream.match_word("more")
                    && stream.match_word("dice")
                {
                    EventPatternAst::RollsDie {
                        player: mtg_ir::trigger::PlayerFilter::You,
                        result: None,
                    }
                } else {
                    stream.restore(cp_die);
                    if stream.match_word("a")
                        && let Some(num) = stream.next().and_then(|t| t.token.as_amount())
                        && let Ok(r) = u32::try_from(num)
                    {
                        EventPatternAst::RollsDie {
                            player: mtg_ir::trigger::PlayerFilter::You,
                            result: Some(r),
                        }
                    } else {
                        return Ok(None);
                    }
                }
            }
        } else if stream.match_word("gain") || stream.match_word("gains") {
            let _ = stream.match_word("life");
            EventPatternAst::LifeGained {
                player: mtg_ir::trigger::PlayerFilter::You,
            }
        } else if stream.match_word("tap") {
            let mut np = parse_noun_phrase(stream)?;
            if !(stream.match_word("for") && stream.match_word("mana")) {
                return Ok(None);
            }
            np.qualifiers.push(QualifierAst::YouControl);
            EventPatternAst::TappedForMana {
                filter: np,
                player: mtg_ir::trigger::PlayerFilter::You,
            }
        } else if stream.match_word("lose") || stream.match_word("loses") {
            if stream.match_word("control") {
                if !stream.match_word("of") {
                    return Ok(None);
                }
                let np = parse_noun_phrase(stream)?;
                EventPatternAst::ControlLost { filter: np }
            } else {
                let _ = stream.match_word("life");
                EventPatternAst::LifeLost {
                    player: mtg_ir::trigger::PlayerFilter::You,
                }
            }
        } else if stream.match_word("create") || stream.match_word("creates") {
            let cp_token = stream.checkpoint();
            let np = if stream.match_word("a") && stream.match_word("token") {
                NounPhraseAst {
                    determiner: None,
                    adjectives: Vec::new(),
                    head: HeadNounAst::Permanent,
                    qualifiers: Vec::new(),
                }
            } else {
                stream.restore(cp_token);
                parse_noun_phrase(stream)?
            };
            EventPatternAst::TokenCreated {
                filter: np,
                player: mtg_ir::trigger::PlayerFilter::You,
            }
        } else if stream.match_word("sacrifice") || stream.match_word("sacrifices") {
            let mut np = parse_noun_phrase(stream)?;
            if np.head != HeadNounAst::SelfToken
                && !np.qualifiers.contains(&QualifierAst::YouControl)
            {
                np.qualifiers.push(QualifierAst::YouControl);
            }
            EventPatternAst::Sacrificed { filter: np }
        } else if stream.match_word("play") || stream.match_word("plays") {
            let _ = stream.match_word("a");
            let _ = stream.match_word("land");
            EventPatternAst::LandPlayed {
                player: mtg_ir::trigger::PlayerFilter::You,
            }
        } else if match_words(stream, &["foretell", "a", "card"]) {
            EventPatternAst::Foretells {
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
        } else if stream.match_word("shuffle") || stream.match_word("shuffles") {
            let _ =
                (stream.match_word("your") || stream.match_word("their") || stream.match_word("a"))
                    && stream.match_word("library");
            EventPatternAst::Shuffles {
                player: mtg_ir::trigger::PlayerFilter::You,
            }
        } else if (stream.match_word("search") || stream.match_word("searches"))
            && (stream.match_word("your") || stream.match_word("their") || stream.match_word("a"))
            && stream.match_word("library")
        {
            EventPatternAst::SearchesLibrary {
                player: mtg_ir::trigger::PlayerFilter::You,
            }
        } else if stream.match_word("proliferate") || stream.match_word("proliferates") {
            EventPatternAst::Proliferate {
                player: mtg_ir::trigger::PlayerFilter::You,
            }
        } else if let Some(action) =
            crate::grammar::keyword_cost::parse_keyword_action_event(stream)
        {
            one_of_the_actions(stream, action)
        } else if stream.match_word("commit")
            && stream.match_word("a")
            && stream.match_word("crime")
        {
            EventPatternAst::CommitsCrime {
                player: mtg_ir::trigger::PlayerFilter::You,
            }
        } else if stream.match_word("expend") {
            let Some(amt) = stream.next().and_then(|t| t.token.as_amount()) else {
                return Err(ParseError::Unparsed(stream.remaining_span()));
            };
            let Ok(amount) = u32::try_from(amt) else {
                return Err(ParseError::Unparsed(stream.remaining_span()));
            };
            EventPatternAst::Expends {
                player: mtg_ir::trigger::PlayerFilter::You,
                amount,
            }
        } else if attempt(stream, |s| {
            (s.match_word("face") || s.match_word("faces"))
                && s.match_word("a")
                && s.match_word("dilemma")
        }) {
            EventPatternAst::FacesDilemma {
                player: mtg_ir::trigger::PlayerFilter::You,
            }
        } else if stream.match_word("reveal") {
            let np = parse_noun_phrase(stream)?;
            if !(stream.match_word("this") && stream.match_word("way")) {
                return Err(ParseError::Unparsed(stream.remaining_span()));
            }
            EventPatternAst::CardRevealed { filter: np }
        } else {
            return Ok(None);
        }
    } else if attempt(stream, |s| {
        s.match_word("an") && s.match_word("opponent") && s.match_word("draws")
    }) {
        let _ = stream.match_word("a") && stream.match_word("card");
        EventPatternAst::DrawCard {
            player: mtg_ir::trigger::PlayerFilter::Opponent,
            order: None,
        }
    } else if attempt(stream, |s| s.match_word("a") && s.match_word("player")) {
        if stream.match_word("draws") {
            let _ = stream.match_word("a") && stream.match_word("card");
            EventPatternAst::DrawCard {
                player: mtg_ir::trigger::PlayerFilter::Any,
                order: None,
            }
        } else if stream.match_word("flips") && stream.match_word("a") && stream.match_word("coin")
        {
            EventPatternAst::FlipsCoin {
                player: mtg_ir::trigger::PlayerFilter::Any,
            }
        } else if stream.match_word("wins")
            && stream.match_word("a")
            && stream.match_word("coin")
            && stream.match_word("flip")
        {
            EventPatternAst::WinsCoinFlip {
                player: mtg_ir::trigger::PlayerFilter::Any,
            }
        } else if stream.match_word("loses")
            && stream.match_word("a")
            && stream.match_word("coin")
            && stream.match_word("flip")
        {
            EventPatternAst::LosesCoinFlip {
                player: mtg_ir::trigger::PlayerFilter::Any,
            }
        } else if attempt(stream, |s| {
            s.match_word("rolls")
                && ((s.match_word("a") && s.match_word("die"))
                    || (s.match_word("one")
                        && s.match_word("or")
                        && s.match_word("more")
                        && s.match_word("dice")))
        }) {
            EventPatternAst::RollsDie {
                player: mtg_ir::trigger::PlayerFilter::Any,
                result: None,
            }
        } else {
            return Ok(None);
        }
    } else if attempt(stream, |s| {
        match_words(s, &["the", "ring", "tempts", "you"])
    }) {
        EventPatternAst::KeywordAction {
            action: mtg_ir::KeywordAction::RingTempts,
            player: mtg_ir::trigger::PlayerFilter::You,
        }
    } else {
        let np = parse_noun_phrase(stream)?;
        if stream.match_word("dies") || stream.match_word("die") {
            EventPatternAst::Dies { filter: np }
        } else if let Some(event) = parse_phasing_event(stream, np.clone()) {
            event
        } else if stream.match_word("mutates") {
            EventPatternAst::Mutates { filter: np }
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
        } else if let Some(event) = parse_keyword_event(stream, &np) {
            event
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
        } else if attempt(stream, |s| match_words(s, &["becomes", "crewed"])) {
            EventPatternAst::Crew { vehicle: np }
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
                skip_unattached_from(stream);
                EventPatternAst::Unattached { attachment: np }
            } else if stream.match_word("monstrous") {
                EventPatternAst::BecomesMonstrous { filter: np }
            } else {
                return Ok(None);
            }
        } else if stream.match_word("is") {
            if stream.match_word("dealt") {
                let excess_only = stream.match_word("excess");
                let combat_only = stream.match_word("combat");
                if !stream.match_word("damage") {
                    return Ok(None);
                }
                EventPatternAst::DealtDamage {
                    target: np,
                    combat_only,
                    excess_only,
                }
            } else if stream.match_word("exiled") {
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
        } else if attempt(stream, |s| match_words(s, &["mentors", "a", "creature"])) {
            EventPatternAst::Mentors { filter: np }
        } else if attempt(stream, |s| match_words(s, &["crews", "a", "vehicle"])) {
            EventPatternAst::Crews {
                creature: np,
                saddles: false,
            }
        } else if attempt(stream, |s| match_words(s, &["saddles", "a", "mount"])) {
            EventPatternAst::Crews {
                creature: np,
                saddles: true,
            }
        } else if stream.match_word("connives") {
            EventPatternAst::Connive { filter: np }
        } else if stream.match_word("fights") {
            EventPatternAst::Fight { filter: np }
        } else if stream.match_word("transforms") {
            parse_transforms_event(stream, np)?
        } else if stream.match_word("resolves") {
            EventPatternAst::SpellResolved
        } else {
            return Ok(None);
        }
    };
    Ok(Some((pattern, one_or_more)))
}

fn one_of_the_actions(stream: &mut TokenStream, first: mtg_ir::KeywordAction) -> EventPatternAst {
    let mut actions = vec![first];
    loop {
        let start = stream.checkpoint();
        let comma = stream.match_exact_token(&Token::Comma);
        if (stream.match_word("or") || comma)
            && let Some(action) = crate::grammar::keyword_cost::parse_keyword_action_event(stream)
        {
            actions.push(action);
            continue;
        }
        stream.restore(start);
        break;
    }
    let mut events: Vec<EventPatternAst> = actions
        .into_iter()
        .map(|action| EventPatternAst::KeywordAction {
            action,
            player: mtg_ir::trigger::PlayerFilter::You,
        })
        .collect();
    if events.len() == 1 {
        events.remove(0)
    } else {
        EventPatternAst::AnyOf(events)
    }
}

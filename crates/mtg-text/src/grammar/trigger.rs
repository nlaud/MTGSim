//! Parser for trigger conditions: "when", "whenever" and "at" abilities.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::condition::parse_condition;
use crate::grammar::effect::parse_sentence;
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

/// What a "deals damage" trigger says the damage goes to: "to an opponent", "to a player or
/// planeswalker", "to a player". No "to" means any recipient.
pub(crate) fn parse_damage_target_filter(
    stream: &mut TokenStream,
) -> mtg_ir::trigger::DamageTargetFilter {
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

/// Matches the words in order, or leaves the stream where it was.
fn match_words(stream: &mut TokenStream, words: &[&str]) -> bool {
    let cp = stream.checkpoint();
    for w in words {
        if !stream.match_word(w) {
            stream.restore(cp);
            return false;
        }
    }
    true
}

/// Matches "leaves the battlefield" or "leave the battlefield" (rule 603.6c). Another zone,
/// such as "leaves your graveyard", does not match, and the stream stays where it was.
pub(crate) fn match_leaves_the_battlefield(stream: &mut TokenStream) -> bool {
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
                    // "blocks a creature" fires once for each attacker it blocks (rule 509.3b).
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
                } else if stream.match_word("becomes") {
                    if stream.match_word("blocked") {
                        // "becomes blocked by a creature" fires once for each blocker (509.3d).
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
            } else if match_words(stream, &["you're"]) || match_words(stream, &["you", "are"]) {
                // "Whenever you're attacked" (rule 508.3b).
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
                    // "Whenever you attack" (508.3d), "Whenever you attack a player" and
                    // "Whenever you attack an opponent" (508.3e).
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
                } else if stream.match_word("discard") {
                    let _ = stream.match_word("a");
                    let _ = stream.match_word("card");
                    EventPatternAst::Discards {
                        player: mtg_ir::trigger::PlayerFilter::You,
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
            let cp_at = stream.checkpoint();
            let at_beginning = stream.match_word("the")
                && stream.match_word("beginning")
                && stream.match_word("of");
            if !at_beginning {
                stream.restore(cp_at);
            }
            if at_beginning {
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
                // The old wording of "at the beginning of the end step" (rule 513.1a).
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
        let (_sub, has_sub) = crate::grammar::effect::subject::try_parse_subject(stream);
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

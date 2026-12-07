//! Parser for one verb clause: the dispatch over every verb.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::effect::counters::parse_put_counters;
use crate::grammar::effect::mana::parse_add_mana;
use crate::grammar::effect::pump::parse_pump_and_keywords;
use crate::grammar::effect::subject::try_parse_subject;
use crate::grammar::effect::token::parse_create_token;
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value};
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

pub fn parse_verb_clause(stream: &mut TokenStream) -> Result<VerbAst, ParseError> {
    parse_verb_clause_for(stream, None)
}

/// The player or source a verb acts for, which a clause joined to it with "and" shares when it
/// names no subject of its own.
pub fn verb_subject(verb: &VerbAst) -> Option<SubjectAst> {
    match verb {
        VerbAst::Draw { player, .. }
        | VerbAst::GainLife { player, .. }
        | VerbAst::LoseLife { player, .. }
        | VerbAst::Sacrifice { player, .. }
        | VerbAst::Mill { player, .. }
        | VerbAst::Discard { player, .. }
        | VerbAst::DiscardHand { player }
        | VerbAst::AddMana { player, .. }
        | VerbAst::CreateToken { player, .. } => Some(player.clone()),
        VerbAst::DealDamage { source, .. } => Some(source.clone()),
        _ => None,
    }
}

/// Parses one verb clause. A clause with no subject of its own takes `inherited`, the subject of
/// the clause before it, as in "you draw a card and lose 1 life".
pub fn parse_verb_clause_for(
    stream: &mut TokenStream,
    inherited: Option<SubjectAst>,
) -> Result<VerbAst, ParseError> {
    let cp = stream.checkpoint();

    // Check for leading subject (e.g. "Its controller", "You", "Target player", "~")
    let (mut subject, has_explicit_subject) = try_parse_subject(stream);
    if !has_explicit_subject && let Some(inherited) = inherited {
        subject = inherited;
    }
    if crate::grammar::effect::exile_link::parse_may_cast_exiled(stream) {
        return Ok(VerbAst::MayCastExiled);
    }
    // "may" makes the effect optional. Only a triggered ability records that, so anywhere else
    // the clause does not parse.
    if stream.peek_word() == Some("may") {
        if stream.may_allowed {
            stream.next();
            stream.may_allowed = false;
        } else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
    }

    // Now look for the verb
    if stream.match_word("destroy") {
        let target = parse_noun_phrase(stream)?;
        let mut cant_be_regenerated = false;
        let cp_reg = stream.checkpoint();
        if (stream.match_word("it") || stream.match_word("they"))
            && (stream.match_word("can't") || stream.match_word("cant"))
            && stream.match_word("be")
            && stream.match_word("regenerated")
        {
            cant_be_regenerated = true;
        } else {
            stream.restore(cp_reg);
        }
        return Ok(VerbAst::Destroy {
            target,
            cant_be_regenerated,
        });
    }

    if stream.match_word("exile") {
        let target = parse_noun_phrase(stream)?;
        if crate::grammar::effect::exile_link::match_face_down(stream) {
            return Ok(VerbAst::ExileFaceDown { target });
        }
        return Ok(VerbAst::Exile { target });
    }

    if let Some(verb) = crate::grammar::effect::combat_entry::parse_reselect(stream)? {
        return Ok(verb);
    }

    if stream.match_word("venture") {
        if !(stream.match_word("into") && stream.match_word("the") && stream.match_word("dungeon"))
        {
            return Err(ParseError::Unparsed("venture".to_string()));
        }
        return Ok(VerbAst::Venture);
    }

    if stream.match_word("transform") {
        let target = if !stream.has_more() || stream.peek_token() == Some(&Token::Period) {
            NounPhraseAst::self_ref()
        } else {
            parse_noun_phrase(stream).unwrap_or(NounPhraseAst::self_ref())
        };
        return Ok(VerbAst::Transform { target });
    }

    if stream.match_word("flip") {
        let target = if !stream.has_more() || stream.peek_token() == Some(&Token::Period) {
            NounPhraseAst::self_ref()
        } else {
            parse_noun_phrase(stream).unwrap_or(NounPhraseAst::self_ref())
        };
        return Ok(VerbAst::Flip { target });
    }

    if stream.match_word("counter") {
        // "counter all other spells"
        let cp_all = stream.checkpoint();
        if stream.match_word("all") {
            let except_source = stream.match_word("other");
            if stream.match_word("spells") {
                return Ok(VerbAst::CounterAllSpells { except_source });
            }
        }
        stream.restore(cp_all);
        let target = parse_noun_phrase(stream)?;
        return Ok(VerbAst::CounterSpell { target });
    }

    // "switch each creature's power and toughness until end of turn"
    if stream.match_word("switch") {
        let determiner = if stream.match_word("each") {
            DeterminerAst::Each
        } else if stream.match_word("target") {
            DeterminerAst::Target
        } else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        };
        if !(stream.match_word("creature's")
            && stream.match_word("power")
            && stream.match_word("and")
            && stream.match_word("toughness")
            && stream.match_word("until")
            && stream.match_word("end")
            && stream.match_word("of")
            && stream.match_word("turn"))
        {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        return Ok(VerbAst::SwitchPt {
            target: NounPhraseAst {
                determiner: Some(determiner),
                adjectives: Vec::new(),
                head: HeadNounAst::Creature,
                qualifiers: Vec::new(),
            },
        });
    }

    if stream.match_word("copy") {
        let target = parse_noun_phrase(stream)?;
        let mut choose_new_targets = false;
        let cp_targets = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Period);
        if (stream.match_word("you")
            || (stream.match_word("its") && stream.match_word("controller")))
            && stream.match_word("may")
            && stream.match_word("choose")
            && stream.match_word("new")
            && (stream.match_word("targets") || stream.match_word("target"))
        {
            choose_new_targets = true;
            if stream.match_word("for") {
                let _ = stream.match_word("the") || stream.match_word("that");
                let _ = stream.match_word("copy");
            }
        } else {
            stream.restore(cp_targets);
        }
        let _ = stream.match_exact_token(&Token::Period);
        if matches!(target.head, HeadNounAst::Ability) {
            return Ok(VerbAst::CopyAbility {
                target,
                choose_new_targets,
            });
        } else {
            return Ok(VerbAst::CopySpell {
                target,
                choose_new_targets,
            });
        }
    }

    if stream.match_word("draw") || stream.match_word("draws") {
        let _ = stream.match_word("cards") || stream.match_word("card");
        let count = parse_value(stream)?;
        let _ = stream.match_word("cards") || stream.match_word("card");
        return Ok(VerbAst::Draw {
            player: subject,
            count,
        });
    }

    if stream.match_word("gain") || stream.match_word("gains") {
        if stream.match_word("control") {
            // Only the controller of the effect can gain control.
            if !matches!(subject, SubjectAst::You) {
                return Err(ParseError::Unparsed(
                    "Someone else gaining control not supported".to_string(),
                ));
            }
            let _ = stream.match_word("of");
            let target = parse_noun_phrase(stream)?;
            let cp_duration = stream.checkpoint();
            let ends_turn = stream.match_word("until")
                && stream.match_word("end")
                && stream.match_word("of")
                && stream.match_word("turn");
            let ends_combat = !ends_turn && {
                stream.restore(cp_duration);
                stream.match_word("until")
                    && stream.match_word("end")
                    && stream.match_word("of")
                    && stream.match_word("combat")
            };
            let duration = if ends_turn {
                DurationAst::UntilEndOfTurn
            } else if ends_combat {
                DurationAst::UntilEndOfCombat
            } else if stream.match_word("for")
                && stream.match_word("as")
                && stream.match_word("long")
                && stream.match_word("as")
            {
                let _ = stream.match_word("you") && stream.match_word("control");
                let _ = stream.match_exact_token(&Token::SelfRef);
                DurationAst::WhileSourceOnBattlefield
            } else {
                DurationAst::Indefinite
            };
            return Ok(VerbAst::GainControl { target, duration });
        }
        let _ = stream.match_word("life");
        let amount = parse_value(stream)?;
        let _ = stream.match_word("life");
        return Ok(VerbAst::GainLife {
            player: subject,
            amount,
        });
    }

    if stream.match_word("mill") || stream.match_word("mills") {
        let count = parse_value(stream)?;
        if !(stream.match_word("cards") || stream.match_word("card")) {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        return Ok(VerbAst::Mill {
            player: subject,
            count,
        });
    }

    if let Some(change) = crate::grammar::effect::turn_structure::parse_turn_structure(stream) {
        return Ok(VerbAst::TurnStructure { change });
    }

    if stream.match_word("discard") || stream.match_word("discards") {
        if let Some(verb) =
            crate::grammar::effect::library::parse_discard_hand(stream, subject.clone())
        {
            return Ok(verb);
        }
        let count = parse_value(stream)?;
        if !(stream.match_word("cards") || stream.match_word("card")) {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        return Ok(VerbAst::Discard {
            player: subject,
            count,
        });
    }

    if stream.match_word("return") {
        if let Some(verb) = crate::grammar::effect::exile_link::parse_return_exiled_with(stream) {
            return Ok(verb);
        }
        let target = parse_noun_phrase(stream)?;
        if stream.match_word("from")
            && stream.match_word("your")
            && stream.match_word("graveyard")
            && stream.match_word("to")
        {
            let to = if stream.match_word("the") && stream.match_word("battlefield") {
                Some(mtg_ir::zone::ZoneKind::Battlefield)
            } else if stream.match_word("your") && stream.match_word("hand") {
                Some(mtg_ir::zone::ZoneKind::Hand)
            } else {
                None
            };
            if let Some(to) = to {
                let mut attach_to = None;
                let mut combat = None;
                if to == mtg_ir::zone::ZoneKind::Battlefield {
                    combat = crate::grammar::effect::combat_entry::parse_combat_entry(stream);
                    let cp_att = stream.checkpoint();
                    let _ = stream.match_exact_token(&Token::Comma);
                    if stream.match_word("attached") && stream.match_word("to") {
                        attach_to = Some(parse_noun_phrase(stream)?);
                    } else {
                        stream.restore(cp_att);
                    }
                }
                return Ok(VerbAst::ReturnFromGraveyard {
                    target,
                    to,
                    attach_to,
                    combat,
                });
            }
        }
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }

    if stream.match_word("lose") || stream.match_word("loses") {
        let _ = stream.match_word("life");
        let amount = parse_value(stream)?;
        let _ = stream.match_word("life");
        return Ok(VerbAst::LoseLife {
            player: subject,
            amount,
        });
    }

    if stream.match_word("deals") || stream.match_word("deal") {
        let _ = stream.match_word("damage");
        let amount = parse_value(stream)?;
        let _ = stream.match_word("damage");
        let _ = stream.match_word("to");
        let target = parse_damage_recipient(stream)?;
        return Ok(VerbAst::DealDamage {
            source: subject,
            amount,
            target,
        });
    }

    if stream.match_word("create") || stream.match_word("creates") {
        return parse_create_token(stream, subject);
    }

    if stream.match_word("put") || stream.match_word("puts") {
        let cp = stream.checkpoint();
        if let Ok(verb) = crate::grammar::effect::library::parse_put_in_library(stream) {
            return Ok(verb);
        }
        stream.restore(cp);
        return parse_put_counters(stream);
    }

    if stream.match_word("add") || stream.match_word("adds") {
        return parse_add_mana(stream, subject);
    }

    if stream.match_word("tap") || stream.match_word("taps") {
        let target = parse_noun_phrase(stream)?;
        return Ok(VerbAst::Tap { target });
    }

    if stream.match_word("untap") || stream.match_word("untaps") {
        let target = parse_noun_phrase(stream)?;
        return Ok(VerbAst::Untap { target });
    }

    if stream.match_word("sacrifice") || stream.match_word("sacrifices") {
        let target = parse_noun_phrase(stream)?;
        return Ok(VerbAst::Sacrifice {
            player: subject,
            target,
        });
    }

    if stream.match_word("prevent") || stream.match_word("prevents") {
        let cp_prev = stream.checkpoint();
        if stream.match_word("all") && stream.match_word("damage") {
            let _ = (stream.match_word("that")
                && stream.match_word("would")
                && stream.match_word("be")
                && stream.match_word("dealt"))
                || stream.match_word("dealt");
            let _ = stream.match_word("this") && stream.match_word("turn");
            if stream.match_word("by") {
                let target = parse_noun_phrase(stream)?;
                let _ = stream.match_word("this") && stream.match_word("turn");
                return Ok(VerbAst::PreventAllDamageFrom {
                    target,
                    duration: DurationAst::UntilEndOfTurn,
                });
            }
            stream.restore(cp_prev);
        } else {
            stream.restore(cp_prev);
        }
        if stream.match_word("all") && stream.match_word("combat") && stream.match_word("damage") {
            let _ = (stream.match_word("that")
                && stream.match_word("would")
                && stream.match_word("be")
                && stream.match_word("dealt"))
                || stream.match_word("dealt");
            let _ = stream.match_word("this") && stream.match_word("turn");
            return Ok(VerbAst::CreateReplacement {
                replacement: ReplacementEffectAst {
                    is_self: false,
                    condition: None,
                    kind: ReplacementKindAst::Damage {
                        source_filter: None,
                        target_filter: None,
                        is_combat: Some(true),
                        modification: DamageModificationAst::PreventAll,
                    },
                },
                duration: DurationAst::UntilEndOfTurn,
            });
        }
        if stream.match_word("the") && stream.match_word("next") {
            let val = parse_value(stream)?;
            let _ = stream.match_word("damage");
            let _ = (stream.match_word("that")
                && stream.match_word("would")
                && stream.match_word("be")
                && stream.match_word("dealt"))
                || stream.match_word("dealt");
            if stream.match_word("to") {
                let target_filter = if stream.match_word("you") {
                    DamageTargetFilterAst::Player(SubjectAst::You)
                } else {
                    let tgt = parse_noun_phrase(stream)?;
                    if matches!(
                        tgt.determiner,
                        Some(
                            DeterminerAst::Target
                                | DeterminerAst::AnotherTarget
                                | DeterminerAst::UpToTarget(_)
                                | DeterminerAst::NTarget(_)
                        )
                    ) || tgt.head == HeadNounAst::AnyTarget
                    {
                        // The shield would apply to every matching creature, not the chosen one.
                        return Err(ParseError::Unparsed(
                            "Damage prevention for a chosen target not supported".to_string(),
                        ));
                    }
                    DamageTargetFilterAst::Creature(Some(tgt))
                };
                if !(stream.match_word("this") && stream.match_word("turn")) {
                    return Err(ParseError::Unparsed(stream.remaining_span()));
                }
                return Ok(VerbAst::CreateReplacement {
                    replacement: ReplacementEffectAst {
                        is_self: false,
                        condition: None,
                        kind: ReplacementKindAst::Damage {
                            source_filter: None,
                            target_filter: Some(target_filter),
                            is_combat: None,
                            modification: DamageModificationAst::PreventNext(val),
                        },
                    },
                    duration: DurationAst::UntilEndOfTurn,
                });
            }
        }
    }

    // Check for pump & keyword grant: "<noun phrase> get(s) <P/T> and/or gain(s) <keywords> until end of turn"
    if !has_explicit_subject {
        stream.restore(cp);
        if let Ok(np) = parse_noun_phrase(stream) {
            if stream.peek_word() == Some("get")
                || stream.peek_word() == Some("gets")
                || stream.peek_word() == Some("gain")
                || stream.peek_word() == Some("gains")
            {
                return parse_pump_and_keywords(stream, np, cp);
            }
            // "creatures can't be blocked this turn"
            if let Some(modifications) = parse_turn_restriction(stream) {
                return Ok(VerbAst::Restrict {
                    target: np,
                    modifications,
                });
            }
            // "<noun phrase> becomes an attacking creature"
            if let Some(entry) =
                crate::grammar::effect::combat_entry::parse_becomes_attacking(stream)
            {
                return Ok(VerbAst::EnterCombat { target: np, entry });
            }
            // "<noun phrase> becomes <type change> until end of turn"
            let cp_become = stream.checkpoint();
            if (stream.match_word("becomes") || stream.match_word("become"))
                && let Some(modifications) =
                    crate::grammar::static_ability::parse_type_change(stream)?
                && ((stream.match_word("until")
                    && stream.match_word("end")
                    && stream.match_word("of")
                    && stream.match_word("turn"))
                    || (stream.match_word("this") && stream.match_word("turn")))
            {
                return Ok(VerbAst::Restrict {
                    target: np,
                    modifications,
                });
            }
            stream.restore(cp_become);
        }
    }

    stream.restore(cp);
    Err(ParseError::Unparsed(stream.remaining_span()))
}

/// Who or what takes damage: "you", "that player", "its controller", or a noun phrase.
pub(crate) fn parse_damage_recipient(
    stream: &mut TokenStream,
) -> Result<NounPhraseAst, ParseError> {
    let head = |head: HeadNounAst| NounPhraseAst {
        determiner: None,
        adjectives: Vec::new(),
        head,
        qualifiers: Vec::new(),
    };
    let cp = stream.checkpoint();
    if stream.match_word("you") && !matches!(stream.peek_word(), Some("control" | "cast")) {
        return Ok(head(HeadNounAst::You));
    }
    stream.restore(cp);
    if stream.match_word("that") && stream.match_word("player") {
        return Ok(head(HeadNounAst::ThatPlayer));
    }
    stream.restore(cp);
    if (stream.match_word("its")
        || (stream.match_word("that")
            && (stream.match_word("creature's")
                || stream.match_word("permanent's")
                || stream.match_word("spell's"))))
        && stream.match_word("controller")
    {
        return Ok(head(HeadNounAst::ItsController));
    }
    stream.restore(cp);
    parse_noun_phrase(stream)
}

/// Reads "can't be blocked this turn", "can't block this turn" and "can't attack this turn".
pub(crate) fn parse_turn_restriction(
    stream: &mut TokenStream,
) -> Option<Vec<ContinuousModificationAst>> {
    let cp = stream.checkpoint();
    if stream.match_word("can't") || stream.match_word("cannot") {
        let modification = if stream.match_word("be") && stream.match_word("blocked") {
            Some(ContinuousModificationAst::CantBeBlocked)
        } else if stream.match_word("block") {
            Some(ContinuousModificationAst::CantBlock)
        } else if stream.match_word("attack") {
            Some(ContinuousModificationAst::CantAttack)
        } else {
            None
        };
        if let Some(modification) = modification
            && ((stream.match_word("this") && stream.match_word("turn"))
                || (stream.match_word("until")
                    && stream.match_word("end")
                    && stream.match_word("of")
                    && stream.match_word("turn")))
        {
            return Some(vec![modification]);
        }
    }
    stream.restore(cp);
    None
}

pub(crate) fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

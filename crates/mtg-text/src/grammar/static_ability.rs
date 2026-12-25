use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::condition::parse_condition;
use crate::grammar::effect::grant::{parse_copy_exceptions, parse_grants};
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value_expression};
use crate::grammar::replacement::parse_enters_counters;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;
use mtg_ir::replacement::{AsEntersChoice, DrawReplacementAction};
use mtg_ir::zone::ZoneKind;

fn parse_multiplier(stream: &mut TokenStream) -> Option<u32> {
    if stream.match_word("twice") {
        return Some(2);
    }
    let cp = stream.checkpoint();
    if (stream.match_exact_token(&Token::Number(3)) || stream.match_word("three"))
        && stream.match_word("times")
    {
        return Some(3);
    }
    stream.restore(cp);
    None
}

pub fn parse_static_line(stream: &mut TokenStream) -> Result<Option<AbilityAst>, ParseError> {
    if !stream.has_more() {
        return Ok(None);
    }

    let cp_start = stream.checkpoint();

    if let Some(ability) = crate::grammar::keywords_among::parse_static(stream)
        .or_else(|| crate::grammar::as_though::parse_static(stream))
        .or_else(|| crate::grammar::cards_have::parse_static(stream))
    {
        return Ok(Some(ability));
    }

    if let Some(kind) = crate::grammar::effect::turn_structure::parse_static_skip(stream) {
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst::self_ref(),
            modifications: Vec::new(),
            condition: None,
            replacement: Some(ReplacementEffectAst {
                is_self: false,
                condition: None,
                kind,
            }),
        })));
    }

    let mut peek_idx = 0;
    while let Some(tok) = stream.peek_at(peek_idx) {
        if tok.token == Token::Period {
            break;
        }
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

    let cp_cant_life = stream.checkpoint();
    if stream.match_word("players")
        && (stream.match_word("can't") || stream.match_word("cannot"))
        && stream.match_word("pay")
        && stream.match_word("life")
    {
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst::self_ref(),
            modifications: Vec::new(),
            condition: None,
            replacement: Some(ReplacementEffectAst {
                is_self: false,
                condition: None,
                kind: ReplacementKindAst::CantHappen {
                    player: SubjectAst::EachPlayer,
                    event: mtg_ir::replacement::ProhibitedEvent::PayLife,
                },
            }),
        })));
    }
    stream.restore(cp_cant_life);

    let cp_search_repl = stream.checkpoint();
    if stream.match_word("if") {
        let player = if stream.match_word("an") && stream.match_word("opponent") {
            Some(mtg_ir::trigger::PlayerFilter::Opponent)
        } else if stream.match_word("you") {
            Some(mtg_ir::trigger::PlayerFilter::You)
        } else if stream.match_word("a") && stream.match_word("player") {
            Some(mtg_ir::trigger::PlayerFilter::Any)
        } else {
            None
        };
        if let Some(player) = player
            && stream.match_word("would")
            && stream.match_word("search")
            && (stream.match_word("a") || stream.match_word("their") || stream.match_word("your"))
            && stream.match_word("library")
            && stream.match_exact_token(&Token::Comma)
            && (stream.match_word("that") && stream.match_word("player")
                || stream.match_word("they")
                || stream.match_word("you"))
            && (stream.match_word("searches") || stream.match_word("search"))
            && stream.match_word("the")
            && stream.match_word("top")
            && let Ok(ValueAst::Fixed(n)) = parse_value_expression(stream)
            && (stream.match_word("cards") || stream.match_word("card"))
            && stream.match_word("of")
            && stream.match_word("that")
            && stream.match_word("library")
            && stream.match_word("instead")
            && n > 0
        {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffectAst {
                    is_self: false,
                    condition: None,
                    kind: ReplacementKindAst::SearchLibraryTop {
                        player,
                        count: n as u32,
                    },
                }),
            })));
        }
    }
    stream.restore(cp_search_repl);

    let cp_surveil_bonus = stream.checkpoint();
    if stream.match_word("you")
        && stream.match_word("may")
        && stream.match_word("look")
        && stream.match_word("at")
        && stream.match_word("an")
        && stream.match_word("additional")
        && let Some(n) = (if stream.match_word("card") {
            Some(1)
        } else if let Ok(ValueAst::Fixed(n)) = parse_value_expression(stream)
            && stream.match_word("cards")
        {
            Some(n)
        } else {
            None
        })
        && stream.match_word("each")
        && stream.match_word("time")
        && stream.match_word("you")
        && stream.match_word("surveil")
        && n > 0
    {
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst::self_ref(),
            modifications: vec![ContinuousModificationAst::SurveilBonus(n as u32)],
            condition: None,
            replacement: None,
        })));
    }
    stream.restore(cp_surveil_bonus);

    let cp_pgl = stream.checkpoint();
    if stream.match_word("noncombat")
        && stream.match_word("damage")
        && stream.match_word("that")
        && stream.match_word("would")
        && stream.match_word("be")
        && stream.match_word("dealt")
        && stream.match_word("to")
        && stream.match_word("you")
    {
        if stream.match_word("is") && stream.match_word("prevented") {
            let _ = stream.match_exact_token(&Token::Period);
            if stream.match_word("you")
                && stream.match_word("gain")
                && stream.match_word("life")
                && stream.match_word("equal")
                && stream.match_word("to")
                && stream.match_word("the")
                && stream.match_word("amount")
                && stream.match_word("of")
                && stream.match_word("damage")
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
                        kind: ReplacementKindAst::Damage {
                            source_filter: None,
                            target_filter: Some(DamageTargetFilterAst::Player(SubjectAst::You)),
                            is_combat: Some(false),
                            modification: DamageModificationAst::PreventAllThenGainLife,
                        },
                    }),
                })));
            }
        }
    }
    stream.restore(cp_pgl);

    let cp_redirect = stream.checkpoint();
    if stream.match_word("all")
        && stream.match_word("damage")
        && stream.match_word("that")
        && stream.match_word("would")
        && stream.match_word("be")
        && stream.match_word("dealt")
        && stream.match_word("to")
        && stream.match_word("you")
        && stream.match_word("is")
        && stream.match_word("dealt")
        && stream.match_word("to")
        && (stream.match_exact_token(&Token::SelfRef) || stream.match_word("this"))
    {
        let _ = stream.match_word("creature");
        if stream.match_word("instead") {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffectAst {
                    is_self: false,
                    condition: None,
                    kind: ReplacementKindAst::Damage {
                        source_filter: None,
                        target_filter: Some(DamageTargetFilterAst::Player(SubjectAst::You)),
                        is_combat: None,
                        modification: DamageModificationAst::RedirectToSource,
                    },
                }),
            })));
        }
    }
    stream.restore(cp_redirect);

    let cp_cant_enter = stream.checkpoint();
    if let Some(card_type) = stream
        .peek_word()
        .and_then(crate::registry::card_types::parse_card_type)
    {
        stream.next();
        if stream.match_word("cards")
            && stream.match_word("in")
            && stream.match_word("graveyards")
            && (stream.match_word("can't") || stream.match_word("cannot"))
            && stream.match_word("enter")
            && stream.match_word("the")
            && stream.match_word("battlefield")
        {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffectAst {
                    is_self: false,
                    condition: None,
                    kind: ReplacementKindAst::CantHappen {
                        player: SubjectAst::EachPlayer,
                        event: mtg_ir::replacement::ProhibitedEvent::CardEntersFromGraveyard {
                            card_type,
                        },
                    },
                }),
            })));
        }
    }
    stream.restore(cp_cant_enter);

    let cp_prevent = stream.checkpoint();
    if stream.match_word("prevent")
        && stream.match_word("all")
        && stream.match_word("damage")
        && stream.match_word("that")
        && let Some(color) = stream
            .peek_word()
            .and_then(crate::registry::colors::parse_color)
    {
        stream.next();
        if (stream.match_word("sources") || stream.match_word("source"))
            && stream.match_word("would")
            && stream.match_word("deal")
            && stream.match_word("to")
            && stream.match_word("you")
        {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffectAst {
                    is_self: false,
                    condition: None,
                    kind: ReplacementKindAst::PreventDamageFromSources {
                        filter: mtg_ir::Filter::Color(color),
                    },
                }),
            })));
        }
    }
    stream.restore(cp_prevent);
    if let Some(ability) = parse_prevents_damage_of(stream) {
        return Ok(Some(ability));
    }

    if let Some(ability) = parse_cast_only_during(stream) {
        return Ok(Some(ability));
    }

    if let Some(ability) = parse_cast_permission(stream)? {
        return Ok(Some(ability));
    }

    if let Some(ability) = parse_cant_cycle(stream) {
        return Ok(Some(ability));
    }

    {
        let cp_act = stream.checkpoint();
        if stream.match_word("activated")
            && stream.match_word("abilities")
            && stream.match_word("of")
        {
            let any_zone = stream.match_word("sources");
            let np = if any_zone {
                let qualifiers = crate::grammar::object_phrase::parse_qualifiers(stream)?;
                Some(NounPhraseAst {
                    determiner: None,
                    adjectives: Vec::new(),
                    head: HeadNounAst::Permanent,
                    qualifiers,
                })
            } else {
                parse_noun_phrase(stream).ok()
            };
            if let Some(np) = np
                && (stream.match_word("can't") || stream.match_word("cannot"))
                && stream.match_word("be")
                && stream.match_word("activated")
            {
                let except_mana = stream.match_word("unless")
                    && stream.match_word("they're")
                    && stream.match_word("mana")
                    && stream.match_word("abilities");
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: np,
                    modifications: vec![ContinuousModificationAst::CantActivateAbilities {
                        except_mana,
                        any_zone,
                        keyword: None,
                    }],
                    condition: None,
                    replacement: None,
                })));
            }
        }
        stream.restore(cp_act);
    }

    if let Some(ability) = parse_activation_cost_change(stream) {
        return Ok(Some(ability));
    }

    if let Some(ability) = parse_keyword_cost_change(stream) {
        return Ok(Some(ability));
    }

    if let Some(ability) = parse_loyalty_cost_change(stream) {
        return Ok(Some(ability));
    }

    if let Some(ability) = parse_additional_trigger(stream) {
        return Ok(Some(ability));
    }
    let cp_pregame = stream.checkpoint();
    if stream.match_word("before")
        && stream.match_word("the")
        && stream.match_word("game")
        && stream.match_word("begins")
    {
        let _ = stream.match_exact_token(&Token::Comma);
        if stream.match_word("choose")
            && (stream.match_word("a") || stream.match_word("one"))
            && stream.match_word("color")
        {
            if stream.match_word("for") {
                let _ = stream.match_exact_token(&Token::SelfRef) || stream.match_word("this");
            }
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: vec![ContinuousModificationAst::ChooseColorBeforeGame],
                condition: None,
                replacement: None,
            })));
        }
    }
    stream.restore(cp_pregame);

    if let Some(ability) = crate::grammar::daybound::becomes_day_as_it_enters(stream) {
        return Ok(Some(ability));
    }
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
        if stream.match_word("pay")
            && stream.match_word("any")
            && stream.match_word("amount")
            && stream.match_word("of")
            && stream.match_word("life")
        {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffectAst {
                    is_self: true,
                    condition: None,
                    kind: ReplacementKindAst::AsEntersChoose {
                        choice: AsEntersChoice::PayAnyLife,
                    },
                }),
            })));
        }
        let cp_exile = stream.checkpoint();
        if stream.match_word("exile")
            && stream.match_word("any")
            && stream.match_word("number")
            && stream.match_word("of")
            && let Ok(cards) = parse_noun_phrase(stream)
            && matches!(cards.head, HeadNounAst::Card)
            && stream.match_word("from")
            && stream.match_word("your")
            && stream.match_word("graveyard")
        {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffectAst {
                    is_self: true,
                    condition: None,
                    kind: ReplacementKindAst::AsEntersExileFromGraveyard { cards },
                }),
            })));
        }
        stream.restore(cp_exile);
        if stream.match_word("you")
            && stream.match_word("may")
            && stream.match_word("pay")
            && let Ok(crate::ast::ValueAst::Fixed(amount)) =
                crate::grammar::object_phrase::parse_value(stream)
        {
            let amount = u32::try_from(amount).unwrap_or(0);
            if stream.match_word("life") {
                let _ = stream.match_exact_token(&Token::Period);
                let cp_tapped = stream.checkpoint();
                let tapped_if_unpaid = stream.match_word("if")
                    && stream.match_word("you")
                    && (stream.match_word("don't")
                        || stream.match_word("dont")
                        || (stream.match_word("do") && stream.match_word("not")))
                    && {
                        let _ = stream.match_exact_token(&Token::Comma);
                        stream.match_word("it")
                            && stream.match_word("enters")
                            && stream.match_word("tapped")
                    };
                if tapped_if_unpaid {
                    let _ = stream.match_exact_token(&Token::Period);
                } else {
                    stream.restore(cp_tapped);
                }
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffectAst {
                        is_self: true,
                        condition: None,
                        kind: ReplacementKindAst::AsEntersChoose {
                            choice: AsEntersChoice::MayPayLife {
                                amount,
                                tapped_if_unpaid,
                            },
                        },
                    }),
                })));
            }
            stream.restore(cp_choice);
        }
        if stream.match_word("choose") {
            let cp_name = stream.checkpoint();
            let named = parse_named_enter_choice(stream)?;
            if named.is_none() {
                stream.restore(cp_name);
                if matches!(stream.peek_word(), Some("a" | "an"))
                    && let Ok(filter) = parse_noun_phrase(stream)
                    && stream.peek_word().is_none()
                {
                    let _ = stream.match_exact_token(&Token::Period);
                    return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                        filter: NounPhraseAst::self_ref(),
                        modifications: Vec::new(),
                        condition: None,
                        replacement: Some(ReplacementEffectAst {
                            is_self: true,
                            condition: None,
                            kind: ReplacementKindAst::AsEntersChoosePermanent { filter },
                        }),
                    })));
                }
            }
            let choice = if named.is_some() {
                named
            } else {
                stream.restore(cp_name);
                let cp_words = stream.checkpoint();
                let first = stream.peek_word().map(str::to_string);
                let words = first.and_then(|first| {
                    stream.next();
                    if !stream.match_word("or") {
                        return None;
                    }
                    let second = stream.peek_word().map(str::to_string)?;
                    stream.next();
                    Some(vec![first, second])
                });
                match words {
                    Some(words) => Some(AsEntersChoice::Words { words }),
                    None => {
                        stream.restore(cp_words);
                        None
                    }
                }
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

    let cp_up = stream.checkpoint();
    let is_turned_up_subject = stream.match_word("as")
        && (stream.match_exact_token(&Token::SelfRef)
            || (stream.match_word("this") && {
                let _ = stream.match_word("aura")
                    || stream.match_word("permanent")
                    || stream.match_word("creature");
                true
            }));
    if is_turned_up_subject
        && stream.match_word("is")
        && stream.match_word("turned")
        && stream.match_word("face")
        && stream.match_word("up")
    {
        let _ = stream.match_exact_token(&Token::Comma);
        if stream.match_word("put") {
            let (counter, count) = parse_enters_counters(stream)?;
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffectAst {
                    is_self: true,
                    condition: None,
                    kind: ReplacementKindAst::AsTurnedFaceUp { counter, count },
                }),
            })));
        }
        let cp_att = stream.checkpoint();
        if stream.match_word("choose")
            && let Some(options) = parse_characteristic_options_after_choose(stream)
        {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffectAst {
                    is_self: true,
                    condition: None,
                    kind: ReplacementKindAst::AsEntersChoose {
                        choice: AsEntersChoice::CharacteristicOptions {
                            options,
                            as_turned_face_up: true,
                        },
                    },
                }),
            })));
        }
        stream.restore(cp_att);
        let optional = stream.match_word("you") && stream.match_word("may");
        if !optional {
            stream.restore(cp_att);
        }
        if stream.match_word("attach")
            && stream.match_word("it")
            && stream.match_word("to")
            && let Ok(np) = parse_noun_phrase(stream)
        {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffectAst {
                    is_self: true,
                    condition: None,
                    kind: ReplacementKindAst::AsTurnedFaceUpAttach {
                        filter: Some(np),
                        optional,
                    },
                }),
            })));
        }
    }
    stream.restore(cp_up);

    let cp_enters_as = stream.checkpoint();
    if stream.match_exact_token(&Token::SelfRef)
        || (stream.match_word("this") && {
            let _ = stream.match_word("creature");
            true
        })
    {
        if stream.match_word("enters")
            && stream.match_word("as")
            && let Some(options) = parse_characteristic_options(stream)
        {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffectAst {
                    is_self: true,
                    condition: None,
                    kind: ReplacementKindAst::AsEntersChoose {
                        choice: AsEntersChoice::CharacteristicOptions {
                            options,
                            as_turned_face_up: false,
                        },
                    },
                }),
            })));
        }
    }
    stream.restore(cp_enters_as);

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
            let cp_bf = stream.checkpoint();
            if !(stream.match_word("on")
                && stream.match_word("the")
                && stream.match_word("battlefield"))
            {
                stream.restore(cp_bf);
            }
            let mut exceptions = parse_copy_exceptions(stream)?;
            let _ = stream.match_exact_token(&Token::Period);
            let cp_linked = stream.checkpoint();
            if stream.match_word("when") {
                stream.restore(cp_linked);
                let sentence = crate::grammar::effect::parse_sentence(stream)?;
                match sentence.verbs.into_iter().next() {
                    Some(VerbAst::ReflexiveTrigger { ability }) => {
                        exceptions.push(ContinuousModificationAst::LinkedTrigger { ability });
                    }
                    _ => return Err(ParseError::Unparsed(stream.remaining_span())),
                }
                let _ = stream.match_exact_token(&Token::Period);
            }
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

    let cp_land = stream.checkpoint();
    if stream.match_word("you")
        && stream.match_word("may")
        && stream.match_word("play")
        && let Some(count) = parse_additional_count(stream)
        && stream.match_word("additional")
        && (stream.match_word("land") || stream.match_word("lands"))
        && ((stream.match_word("on")
            && stream.match_word("each")
            && stream.match_word("of")
            && stream.match_word("your")
            && stream.match_word("turns"))
            || (stream.match_word("each") && stream.match_word("turn")))
    {
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst::self_ref(),
            modifications: vec![ContinuousModificationAst::AdditionalLandPlays(count)],
            condition: None,
            replacement: None,
        })));
    }
    stream.restore(cp_land);

    let cp_villainous = stream.checkpoint();
    let faces_again = match_words(
        stream,
        &[
            "if",
            "an",
            "opponent",
            "would",
            "face",
            "a",
            "villainous",
            "choice",
        ],
    ) && stream.match_exact_token(&Token::Comma)
        && (match_words(stream, &["they", "face"])
            || match_words(stream, &["that", "player", "faces"]))
        && match_words(stream, &["that", "choice", "an", "additional", "time"]);
    if faces_again {
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst::self_ref(),
            modifications: vec![ContinuousModificationAst::ExtraVillainousChoice(1)],
            condition: None,
            replacement: None,
        })));
    }
    stream.restore(cp_villainous);

    if match_words(stream, &["permanents", "can't", "phase", "in"]) {
        let _ = stream.match_exact_token(&Token::Period);
        if !stream.has_more() {
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: vec![ContinuousModificationAst::CantPhaseIn],
                condition: None,
                replacement: None,
            })));
        }
    }
    stream.restore(cp_villainous);

    let cp_block_tax = stream.checkpoint();
    if stream.match_word("creatures")
        && (stream.match_word("can't") || stream.match_word("cannot"))
        && stream.match_word("block")
        && stream.match_word("unless")
        && stream.match_word("their")
        && stream.match_word("controller")
        && stream.match_word("pays")
        && let Ok(costs) = crate::grammar::cost::parse_costs(stream)
        && let [CostAst::Mana(mana)] = costs.as_slice()
        && mana.generic > 0
        && *mana
            == (mtg_ir::mana::ManaCost {
                generic: mana.generic,
                ..Default::default()
            })
    {
        let generic = mana.generic;
        while stream.has_more() && stream.peek_token() != Some(&Token::Period) {
            stream.next();
        }
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst::self_ref(),
            modifications: vec![ContinuousModificationAst::BlockTax { generic }],
            condition: None,
            replacement: None,
        })));
    }
    stream.restore(cp_block_tax);

    let cp_tax = stream.checkpoint();
    if stream.match_word("creatures")
        && (stream.match_word("can't") || stream.match_word("cannot"))
        && stream.match_word("attack")
        && stream.match_word("you")
    {
        let walkers = stream.match_word("or")
            && stream.match_word("planeswalkers")
            && stream.match_word("you")
            && stream.match_word("control");
        if stream.match_word("unless")
            && stream.match_word("their")
            && stream.match_word("controller")
            && stream.match_word("pays")
            && let Ok(costs) = crate::grammar::cost::parse_costs(stream)
            && let [CostAst::Mana(mana)] = costs.as_slice()
            && mana.generic > 0
            && *mana
                == (mtg_ir::mana::ManaCost {
                    generic: mana.generic,
                    ..Default::default()
                })
        {
            let generic = mana.generic;
            while stream.has_more() && stream.peek_token() != Some(&Token::Period) {
                stream.next();
            }
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: vec![ContinuousModificationAst::AttackTax { generic, walkers }],
                condition: None,
                replacement: None,
            })));
        }
    }
    stream.restore(cp_tax);

    let cp_gy = stream.checkpoint();
    if stream.match_word("you")
        && stream.match_word("may")
        && (stream.match_word("cast") || stream.match_word("play"))
        && let Some(card_type) = stream
            .peek_word()
            .and_then(crate::registry::card_types::parse_card_type)
        && stream.next().is_some()
        && (stream.match_word("cards") || card_type == mtg_ir::CardType::Land)
        && stream.match_word("from")
        && stream.match_word("your")
        && stream.match_word("graveyard")
    {
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst {
                determiner: None,
                adjectives: vec![AdjectiveAst::CardType(card_type)],
                head: HeadNounAst::Spell,
                qualifiers: Vec::new(),
            },
            modifications: vec![ContinuousModificationAst::CastFromGraveyard { gains: Vec::new() }],
            condition: None,
            replacement: None,
        })));
    }
    stream.restore(cp_gy);

    for (words, modification) in [
        (
            &[
                "play", "with", "the", "top", "card", "of", "your", "library", "revealed",
            ][..],
            ContinuousModificationAst::RevealTopOfLibrary,
        ),
        (
            &[
                "the", "top", "card", "of", "your", "library", "is", "revealed",
            ][..],
            ContinuousModificationAst::RevealTopOfLibrary,
        ),
        (
            &[
                "you", "may", "cast", "spells", "from", "the", "top", "of", "your", "library",
            ][..],
            ContinuousModificationAst::MayCastFromLibraryTop,
        ),
        (
            &[
                "you", "may", "look", "at", "the", "top", "card", "of", "your", "library", "any",
                "time",
            ][..],
            ContinuousModificationAst::LookAtTopOfLibrary,
        ),
        (
            &[
                "you", "may", "look", "at", "the", "top", "card", "of", "your", "library", "at",
                "any", "time",
            ][..],
            ContinuousModificationAst::LookAtTopOfLibrary,
        ),
        (
            &[
                "you", "may", "plot", "nonland", "cards", "from", "the", "top", "of", "your",
                "library",
            ][..],
            ContinuousModificationAst::MayPlotFromLibraryTop,
        ),
        (
            &[
                "you", "may", "plot", "cards", "from", "the", "top", "of", "your", "library",
            ][..],
            ContinuousModificationAst::MayPlotFromLibraryTop,
        ),
    ] {
        let cp_top = stream.checkpoint();
        if words.iter().all(|w| stream.match_word(w)) {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: vec![modification],
                condition: None,
                replacement: None,
            })));
        }
        stream.restore(cp_top);
    }

    if let Some(ability) = plot_on_library_top(stream) {
        return Ok(Some(ability));
    }
    if let Some(ability) = discard_to_library_top(stream) {
        return Ok(Some(ability));
    }
    if let Some(ability) = activate_again(stream) {
        return Ok(Some(ability));
    }
    if let Some(ability) = plotting_costs(stream) {
        return Ok(Some(ability));
    }

    let cp_if = stream.checkpoint();
    if stream.match_word("if") {
        let is_self = stream.match_exact_token(&Token::SelfRef);
        if (is_self || stream.match_word("a") && stream.match_word("card"))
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
                        is_self,
                        condition: None,
                        kind: ReplacementKindAst::ZoneChange {
                            filter: None,
                            from: None,
                            to: ZoneKind::Graveyard,
                            replacement_to: ZoneKind::Exile,
                            delayed: None,
                        },
                    }),
                })));
            }
        }
        stream.restore(cp_if);
        let cp_regen = stream.checkpoint();
        if stream.match_word("if")
            && (stream.match_exact_token(&Token::SelfRef)
                || (stream.match_word("this")
                    && (stream.match_word("creature") || stream.match_word("permanent"))))
            && stream.match_word("would")
            && stream.match_word("be")
            && stream.match_word("destroyed")
            && stream.match_exact_token(&Token::Comma)
        {
            let _ = stream.match_word("instead");
            if stream.match_word("regenerate")
                && (stream.match_word("it") || stream.match_exact_token(&Token::SelfRef))
            {
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: vec![ContinuousModificationAst::StaticRegenerate],
                    condition: None,
                    replacement: None,
                })));
            }
        }
        stream.restore(cp_regen);

        let cp_mill = stream.checkpoint();
        if stream.match_word("if")
            && stream.match_word("an")
            && stream.match_word("opponent")
            && stream.match_word("would")
            && stream.match_word("mill")
            && (stream.match_word("one") || stream.match_exact_token(&Token::Number(1)))
            && stream.match_word("or")
            && stream.match_word("more")
            && stream.match_word("cards")
            && stream.match_exact_token(&Token::Comma)
            && stream.match_word("they")
            && stream.match_word("mill")
            && let Some(multiplier) = parse_multiplier(stream)
            && stream.match_word("that")
            && stream.match_word("many")
            && stream.match_word("cards")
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
                    kind: ReplacementKindAst::Mill {
                        player: SubjectAst::TargetOpponent,
                        multiplier,
                    },
                }),
            })));
        }
        stream.restore(cp_mill);

        let cp_if2 = stream.checkpoint();
        stream.match_word("if");

        let is_one = stream.match_word("one") || stream.match_exact_token(&Token::Number(1));
        if is_one && stream.match_word("or") && stream.match_word("more") {
            let card_type = stream
                .match_word("creature")
                .then_some(mtg_ir::card_type::CardType::Creature);
            if stream.match_word("tokens")
                && stream.match_word("would")
                && stream.match_word("be")
                && stream.match_word("created")
            {
                let _ = stream.match_word("under")
                    && stream.match_word("your")
                    && stream.match_word("control");
                let _ = stream.match_exact_token(&Token::Comma);
                let multiplier = if stream.match_word("double") {
                    Some(2)
                } else {
                    parse_multiplier(stream)
                };
                if let Some(multiplier) = multiplier
                    && stream.match_word("that")
                    && stream.match_word("many")
                    && {
                        let _ = stream.match_word("of") && stream.match_word("those");
                        stream.match_word("tokens")
                    }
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
                                multiplier,
                                card_type,
                            },
                        }),
                    })));
                }
            }
        }
        stream.restore(cp_if2);
        let cp_mana = stream.checkpoint();
        if stream.match_word("if") && stream.match_word("you") && stream.match_word("tap") {
            let np = crate::grammar::object_phrase::parse_noun_phrase(stream)?;
            if stream.match_word("for") && stream.match_word("mana") {
                let _ = stream.match_exact_token(&Token::Comma);
                let _ = stream.match_word("it") && stream.match_word("produces");
                let multiplier = parse_multiplier(stream);
                if let Some(multiplier) = multiplier
                    && stream.match_word("as")
                    && stream.match_word("much")
                {
                    let _ = stream.match_word("of");
                    let _ = stream.match_word("that");
                    let _ = stream.match_word("mana");
                    if stream.match_word("instead") {
                        let _ = stream.match_exact_token(&Token::Period);
                        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                            filter: NounPhraseAst::self_ref(),
                            modifications: Vec::new(),
                            condition: None,
                            replacement: Some(ReplacementEffectAst {
                                is_self: false,
                                condition: None,
                                kind: ReplacementKindAst::ManaProduction {
                                    player: SubjectAst::You,
                                    filter: np,
                                    multiplier,
                                },
                            }),
                        })));
                    }
                }
            }
        }
        stream.restore(cp_mana);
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
        let cp_if3b = stream.checkpoint();
        stream.match_word("if");
        if stream.match_word("you")
            && stream.match_word("would")
            && stream.match_word("draw")
            && (stream.match_word("one") || stream.match_exact_token(&Token::Number(1)))
            && stream.match_word("or")
            && stream.match_word("more")
            && stream.match_word("cards")
        {
            let _ = stream.match_exact_token(&Token::Comma);
            if stream.match_word("you")
                && stream.match_word("draw")
                && stream.match_word("that")
                && stream.match_word("many")
                && stream.match_word("cards")
                && stream.match_word("plus")
                && (stream.match_word("one") || stream.match_exact_token(&Token::Number(1)))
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
                            step: None,
                            action: DrawReplacementAction::OneMoreCard,
                        },
                    }),
                })));
            }
        }
        stream.restore(cp_if3b);
        let cp_if4 = stream.checkpoint();
        stream.match_word("if");

        if stream.match_word("you")
            && stream.match_word("would")
            && stream.match_word("gain")
            && stream.match_word("life")
        {
            let _ = stream.match_exact_token(&Token::Comma);
            if let Some(modification) = parse_life_gain_change(stream)? {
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
                            modification,
                        },
                    }),
                })));
            }
        }
        stream.restore(cp_if4);
        let cp_pay = stream.checkpoint();
        stream.match_word("if");
        if stream.match_word("you")
            && stream.match_word("would")
            && stream.match_word("pay")
            && stream.match_word("life")
            && stream.match_word("while")
            && stream.match_word("your")
            && stream.match_word("library")
            && stream.match_word("has")
            && stream.match_word("at")
            && stream.match_word("least")
            && stream.match_word("that")
            && stream.match_word("many")
            && stream.match_word("cards")
            && stream.match_word("in")
            && stream.match_word("it")
        {
            let _ = stream.match_exact_token(&Token::Comma);
            if stream.match_word("exile")
                && stream.match_word("that")
                && stream.match_word("many")
                && stream.match_word("cards")
                && stream.match_word("from")
                && stream.match_word("the")
                && stream.match_word("top")
                && stream.match_word("of")
                && (stream.match_word("your") || stream.match_word("that"))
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
                        kind: ReplacementKindAst::PayLifeExileTop {
                            player: SubjectAst::You,
                        },
                    }),
                })));
            }
        }
        stream.restore(cp_pay);
        let cp_if4b = stream.checkpoint();
        stream.match_word("if");
        let is_one = stream.match_word("one") || stream.match_exact_token(&Token::Number(1));
        if is_one
            && stream.match_word("or")
            && stream.match_word("more")
            && stream.match_word("counters")
            && stream.match_word("would")
            && stream.match_word("be")
            && stream.match_word("put")
            && stream.match_word("on")
            && stream.match_word("a")
            && stream.match_word("permanent")
            && stream.match_word("you")
            && stream.match_word("control")
        {
            let _ = stream.match_exact_token(&Token::Comma);
            let modification = if stream.match_word("twice")
                && stream.match_word("that")
                && stream.match_word("many")
            {
                Some(mtg_ir::replacement::CounterModification::Double)
            } else if stream.match_word("that")
                && stream.match_word("many")
                && stream.match_word("plus")
            {
                let amount = if stream.match_word("one") {
                    Some(1)
                } else {
                    match stream.next().map(|t| &t.token) {
                        Some(Token::Number(n)) => u32::try_from(*n).ok(),
                        _ => None,
                    }
                };
                amount.map(|amount| mtg_ir::replacement::CounterModification::Add { amount })
            } else {
                None
            };
            if let Some(modification) = modification
                && stream.match_word("of")
                && stream.match_word("those")
                && stream.match_word("counters")
                && stream.match_word("are")
                && stream.match_word("put")
                && stream.match_word("on")
                && stream.match_word("it")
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
                        kind: ReplacementKindAst::Counters {
                            player: SubjectAst::You,
                            modification,
                        },
                    }),
                })));
            }
        }
        stream.restore(cp_if4b);
        let cp_if5 = stream.checkpoint();
        stream.match_word("if");

        if stream.match_word("a")
            && stream.match_word("source")
            && stream.match_word("would")
            && stream.match_word("deal")
            && stream.match_word("damage")
            && stream.match_word("to")
        {
            let cp_general = stream.checkpoint();
            if let Some(ability) = crate::grammar::replacement::parse_damage_replacement(stream)? {
                return Ok(Some(ability));
            }
            stream.restore(cp_general);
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
        let cp_if5b = stream.checkpoint();
        stream.match_word("if");
        if let Some(ability) = crate::grammar::replacement::parse_enters_under_control(stream)? {
            return Ok(Some(ability));
        }
        stream.restore(cp_if5b);
        let cp_src = stream.checkpoint();
        stream.match_word("if");
        if stream.match_word("a") && stream.match_word("source") {
            let mine = stream.match_word("you") && stream.match_word("control");
            if stream.match_word("would")
                && stream.match_word("deal")
                && stream.match_word("damage")
                && stream.match_word("to")
            {
                let player = if stream.match_word("a") && stream.match_word("player") {
                    Some(SubjectAst::EachPlayer)
                } else if stream.match_word("an") && stream.match_word("opponent") {
                    Some(SubjectAst::EachOpponent)
                } else {
                    None
                };
                let _ = stream.match_exact_token(&Token::Comma);
                if let Some(player) = player
                    && stream.match_word("it")
                    && stream.match_word("deals")
                    && (stream.match_word("double") || stream.match_word("twice"))
                    && stream.match_word("that")
                    && stream.match_word("damage")
                    && stream.match_word("instead")
                {
                    let _ = stream.match_exact_token(&Token::Period);
                    let source_filter = mine.then(|| NounPhraseAst {
                        determiner: None,
                        adjectives: Vec::new(),
                        head: HeadNounAst::Permanent,
                        qualifiers: vec![QualifierAst::YouControl],
                    });
                    return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                        filter: NounPhraseAst::self_ref(),
                        modifications: Vec::new(),
                        condition: None,
                        replacement: Some(ReplacementEffectAst {
                            is_self: false,
                            condition: None,
                            kind: ReplacementKindAst::Damage {
                                source_filter,
                                target_filter: Some(DamageTargetFilterAst::Player(player)),
                                is_combat: None,
                                modification: DamageModificationAst::Double,
                            },
                        }),
                    })));
                }
            }
        }
        stream.restore(cp_src);
        let cp_if6 = stream.checkpoint();
        stream.match_word("if");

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
                                delayed: None,
                            },
                        }),
                    })));
                }
            }
        }
        stream.restore(cp_if6);

        let cp_if7 = stream.checkpoint();
        stream.match_word("if");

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
                    let delayed = parse_replacement_delayed_trigger(stream);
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
                                delayed,
                            },
                        }),
                    })));
                }
            }
        }
        stream.restore(cp_if7);

        let cp_coin = stream.checkpoint();
        stream.match_word("if");
        let coin_player = if stream.match_word("you") {
            Some(SubjectAst::You)
        } else if stream.match_word("a") && stream.match_word("player") {
            Some(SubjectAst::EachPlayer)
        } else {
            None
        };
        if let Some(player) = coin_player
            && stream.match_word("would")
            && stream.match_word("flip")
            && stream.match_word("a")
            && stream.match_word("coin")
        {
            let _ = stream.match_exact_token(&Token::Comma);
            let mut result = None;
            let mut win = false;
            if stream.match_word("it") && stream.match_word("comes") && stream.match_word("up") {
                if stream.match_word("heads") {
                    result = Some(mtg_ir::CoinSide::Heads);
                } else if stream.match_word("tails") {
                    result = Some(mtg_ir::CoinSide::Tails);
                }
                let _ = stream.match_word("and");
            }
            if stream.match_word("you")
                && stream.match_word("win")
                && (stream.match_word("that") || stream.match_word("the"))
                && stream.match_word("flip")
            {
                win = true;
            }
            if (result.is_some() || win) && stream.match_word("instead") {
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffectAst {
                        is_self: false,
                        condition: None,
                        kind: ReplacementKindAst::CoinFlip {
                            player,
                            result,
                            win,
                        },
                    }),
                })));
            }
        }
        stream.restore(cp_coin);
    }
    stream.restore(cp_if);

    {
        let cp_rad = stream.checkpoint();
        if stream.match_word("you")
            && stream.match_word("gain")
            && stream.match_word("life")
            && ((stream.match_word("rather")
                && stream.match_word("than")
                && stream.match_word("lose"))
                || (stream.match_word("instead")
                    && stream.match_word("of")
                    && stream.match_word("losing")))
            && stream.match_word("life")
            && stream.match_word("from")
            && stream.match_word("radiation")
        {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffectAst {
                    is_self: false,
                    condition: None,
                    kind: ReplacementKindAst::RadiationGain,
                }),
            })));
        }
        stream.restore(cp_rad);
    }

    if let Some(ab) = parse_die_modifier_static(stream) {
        return Ok(Some(ab));
    }

    let cp_cond_tapped = stream.checkpoint();
    if stream.match_word("if") && stream.match_exact_token(&Token::Variable('X')) {
        if stream.match_word("is") {
            if let Ok(value) = crate::grammar::object_phrase::parse_value(stream) {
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

    if let Some(escapes) = crate::grammar::escapes_with::parse_escapes_with(stream)? {
        return Ok(Some(escapes));
    }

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
            } else if stream.match_word("with") {
                let (counter, count) = parse_enters_counters(stream)?;
                let _ = stream.match_exact_token(&Token::Period);
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffectAst {
                        is_self: false,
                        condition: None,
                        kind: ReplacementKindAst::EntersWithCounters {
                            filter: Some(np),
                            counter,
                            count,
                        },
                    }),
                })));
            }
        }
    }
    stream.restore(cp_other_et);

    let cp_cast_gy = stream.checkpoint();
    if stream.match_word("you")
        && stream.match_word("may")
        && stream.match_word("cast")
        && stream.match_exact_token(&Token::SelfRef)
        && stream.match_word("from")
        && stream.match_word("your")
        && stream.match_word("graveyard")
    {
        let mut condition = None;
        let mut permission = ContinuousModificationAst::CastableFromGraveyard;
        for keyword in [
            mtg_ir::KeywordId::Bestow,
            mtg_ir::KeywordId::Blitz,
            mtg_ir::KeywordId::Warp,
        ] {
            if match_words(stream, &["using", "its", keyword.name(), "ability"]) {
                permission = ContinuousModificationAst::CastableFromGraveyardFor(keyword);
            }
        }
        let cp_as = stream.checkpoint();
        if stream.match_word("as") && stream.match_word("long") && stream.match_word("as") {
            condition = Some(parse_condition(stream)?);
        } else {
            stream.restore(cp_as);
        }
        let _ = stream.match_exact_token(&Token::Period);
        if !stream.has_more() {
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: vec![permission],
                condition,
                replacement: None,
            })));
        }
    }
    stream.restore(cp_cast_gy);

    let cp_life = stream.checkpoint();
    {
        use mtg_ir::continuous::PlayerScope;
        let scope = if stream.match_word("players") {
            Some(PlayerScope::Everyone)
        } else if stream.match_word("you") {
            Some(PlayerScope::You)
        } else if stream.match_word("your") && stream.match_word("opponents") {
            Some(PlayerScope::Opponents)
        } else {
            None
        };
        if let Some(scope) = scope
            && stream.match_word("can't")
        {
            let cp_draw = stream.checkpoint();
            if stream.match_word("draw") {
                let more_than_one = if stream.match_word("cards") {
                    Some(false)
                } else if stream.match_word("more")
                    && stream.match_word("than")
                    && (stream.match_word("one") || stream.match_exact_token(&Token::Number(1)))
                    && stream.match_word("card")
                {
                    let _ = stream.match_word("each") && stream.match_word("turn");
                    Some(true)
                } else {
                    None
                };
                let _ = stream.match_exact_token(&Token::Period);
                if let Some(more_than_one) = more_than_one
                    && !stream.has_more()
                {
                    return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                        filter: NounPhraseAst::self_ref(),
                        modifications: vec![if more_than_one {
                            ContinuousModificationAst::CantDrawMoreThanOne(scope)
                        } else {
                            ContinuousModificationAst::CantDraw(scope)
                        }],
                        condition: None,
                        replacement: None,
                    })));
                }
            }
            stream.restore(cp_draw);
            let gain = stream.match_word("gain");
            if (gain || stream.match_word("lose")) && stream.match_word("life") {
                let _ = stream.match_exact_token(&Token::Period);
                if !stream.has_more() {
                    return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                        filter: NounPhraseAst::self_ref(),
                        modifications: vec![if gain {
                            ContinuousModificationAst::CantGainLife(scope)
                        } else {
                            ContinuousModificationAst::CantLoseLife(scope)
                        }],
                        condition: None,
                        replacement: None,
                    })));
                }
            }
        }
    }
    stream.restore(cp_life);

    let cp_any_color = stream.checkpoint();
    if stream.match_word("you")
        && (stream.match_word("may") || stream.match_word("can"))
        && stream.match_word("spend")
        && stream.match_word("mana")
        && stream.match_word("as")
        && stream.match_word("though")
        && stream.match_word("it")
        && stream.match_word("were")
        && stream.match_word("mana")
        && stream.match_word("of")
        && stream.match_word("any")
        && stream.match_word("color")
    {
        let _ = stream.match_exact_token(&Token::Period);
        if !stream.has_more() {
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: vec![ContinuousModificationAst::SpendManaAsAnyColor],
                condition: None,
                replacement: None,
            })));
        }
    }
    stream.restore(cp_any_color);

    let cp_reveal = stream.checkpoint();
    if stream.match_word("you")
        && stream.match_word("may")
        && stream.match_word("reveal")
        && stream.match_word("the")
        && stream.match_word("first")
        && stream.match_word("card")
        && stream.match_word("you")
        && stream.match_word("draw")
        && {
            let _ = stream.match_word("in");
            true
        }
        && stream.match_word("each")
        && stream.match_word("turn")
        && stream.match_word("as")
        && stream.match_word("you")
        && stream.match_word("draw")
        && stream.match_word("it")
    {
        let _ = stream.match_exact_token(&Token::Period);
        if !stream.has_more() {
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: vec![ContinuousModificationAst::RevealFirstDraw],
                condition: None,
                replacement: None,
            })));
        }
    }
    stream.restore(cp_reveal);
    if crate::grammar::trigger::match_words(stream, &["as", "you", "cascade"])
        && stream.match_exact_token(&Token::Comma)
        && crate::grammar::trigger::match_words(
            stream,
            &["you", "may", "put", "a", "land", "card", "from", "among"],
        )
        && (crate::grammar::trigger::match_words(stream, &["the", "exiled", "cards"])
            || crate::grammar::trigger::match_words(stream, &["those", "cards"]))
        && crate::grammar::trigger::match_words(stream, &["onto", "the", "battlefield", "tapped"])
    {
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst::self_ref(),
            modifications: vec![ContinuousModificationAst::PutLandAsYouCascade],
            condition: None,
            replacement: None,
        })));
    }
    stream.restore(cp_reveal);

    let cp_double = stream.checkpoint();
    if stream.match_word("if")
        && stream.match_word("you")
        && stream.match_word("would")
        && stream.match_word("put")
        && (stream.match_word("one") || stream.match_exact_token(&Token::Number(1)))
        && stream.match_word("or")
        && stream.match_word("more")
        && let double_kind = crate::grammar::object_phrase::parse_counter_kind(stream)
        && stream.match_word("counters")
        && stream.match_word("on")
        && stream.match_word("a")
        && stream.match_word("permanent")
        && stream.match_exact_token(&Token::Comma)
        && stream.match_word("put")
        && stream.match_word("twice")
        && stream.match_word("that")
        && stream.match_word("many")
        && stream.match_word("instead")
    {
        let _ = stream.match_exact_token(&Token::Period);
        if !stream.has_more() {
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: vec![ContinuousModificationAst::DoubleCountersYouPut(double_kind)],
                condition: None,
                replacement: None,
            })));
        }
    }
    stream.restore(cp_double);

    let cp_you_have = stream.checkpoint();
    if stream.match_word("you") && stream.match_word("have") {
        if let Some(kas) = crate::grammar::keyword_ability::parse_keyword_abilities(stream) {
            let _ = stream.match_exact_token(&Token::Period);
            if !stream.has_more() {
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: kas
                        .into_iter()
                        .map(ContinuousModificationAst::PlayerKeywordWith)
                        .collect(),
                    condition: None,
                    replacement: None,
                })));
            }
        } else if let Some(kw) = crate::grammar::effect::pump::try_parse_next_keyword(stream) {
            let _ = stream.match_exact_token(&Token::Period);
            if !stream.has_more() {
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: vec![ContinuousModificationAst::PlayerKeyword(kw)],
                    condition: None,
                    replacement: None,
                })));
            }
        }
    }
    stream.restore(cp_you_have);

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

    let mut leading_condition = None;
    let cp_leading = stream.checkpoint();
    if stream.match_word("as") && stream.match_word("long") && stream.match_word("as") {
        match parse_condition(stream) {
            Ok(c) if stream.match_exact_token(&Token::Comma) => leading_condition = Some(c),
            _ => stream.restore(cp_leading),
        }
    } else {
        stream.restore(cp_leading);
        if stream.match_word("during")
            && stream.match_word("your")
            && stream.match_word("turn")
            && stream.match_exact_token(&Token::Comma)
        {
            leading_condition = Some(ConditionAst::YourTurn);
        } else {
            stream.restore(cp_leading);
        }
    }

    let cp_subj = stream.checkpoint();
    let subject = match paired_subject(stream, leading_condition.as_ref())
        .map_or_else(|| parse_noun_phrase(stream), Ok)
    {
        Ok(np) if np.head == HeadNounAst::It => {
            if !leading_condition.as_ref().is_some_and(names_source) {
                stream.restore(cp_start);
                return Ok(None);
            }
            NounPhraseAst::self_ref()
        }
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
    let mut condition = leading_condition;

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
    if stream.peek_word() == Some("this")
        && matches!(stream.peek_at(1).map(|t| &t.token), Some(Token::Word(w)) if w == "turn")
    {
        stream.restore(cp_start);
        return Ok(None);
    }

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
        let is_cost = modifications.iter().all(|m| {
            matches!(
                m,
                ContinuousModificationAst::CostReduction(_)
                    | ContinuousModificationAst::CostIncrease(_)
            )
        });
        if stream.match_word("if") {
            match parse_condition(stream) {
                Ok(c)
                    if condition.is_none()
                        && (is_cost || crate::grammar::counted::is_about_devoured(&c)) =>
                {
                    condition = Some(c)
                }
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

fn paired_subject(
    stream: &mut TokenStream,
    condition: Option<&ConditionAst>,
) -> Option<NounPhraseAst> {
    let names_both = matches!(condition, Some(ConditionAst::Paired))
        && (match_words(stream, &["both", "creatures"])
            || match_words(stream, &["each", "of", "those", "creatures"]));
    names_both.then(|| NounPhraseAst {
        head: HeadNounAst::PairedCreatures,
        ..NounPhraseAst::self_ref()
    })
}

fn names_source(condition: &ConditionAst) -> bool {
    match condition {
        ConditionAst::YouControl(np) => np.head == HeadNounAst::SelfToken,
        ConditionAst::Monstrous
        | ConditionAst::HadToAttack
        | ConditionAst::SourceInZone(_)
        | ConditionAst::SourceNotInZones(_) => true,
        ConditionAst::All(all) => all.iter().any(names_source),
        _ => false,
    }
}

fn parse_life_gain_change(
    stream: &mut TokenStream,
) -> Result<Option<LifeGainModificationAst>, ParseError> {
    let cp = stream.checkpoint();
    if !stream.match_word("you") {
        return Ok(None);
    }
    let change = if stream.match_word("draw") {
        (stream.match_word("that") && stream.match_word("many") && stream.match_word("cards"))
            .then_some(LifeGainModificationAst::DrawThatMany)
    } else if !stream.match_word("gain") {
        None
    } else {
        let twice = stream.match_word("twice") || stream.match_word("double");
        if !(stream.match_word("that") && stream.match_word("much") && stream.match_word("life")) {
            None
        } else if twice {
            Some(LifeGainModificationAst::Double)
        } else if stream.match_word("plus") {
            Some(LifeGainModificationAst::Add(parse_value_expression(
                stream,
            )?))
        } else {
            None
        }
    };
    if change.is_none() || !stream.match_word("instead") {
        stream.restore(cp);
        return Ok(None);
    }
    Ok(change)
}

pub(crate) fn parse_type_change(
    stream: &mut TokenStream,
) -> Result<Option<Vec<ContinuousModificationAst>>, ParseError> {
    let cp = stream.checkpoint();
    let cp_article = stream.checkpoint();
    if !(stream.match_word("a") || stream.match_word("an")) {
        let mut colors = Vec::new();
        while let Some(word) = stream.peek_word() {
            let lower = word.to_lowercase();
            if let Some(color) = crate::registry::parse_color(&lower) {
                if !colors.contains(&color) {
                    colors.push(color);
                }
                stream.next();
                let _ = stream.match_exact_token(&Token::Comma);
                let _ = stream.match_word("and");
            } else {
                break;
            }
        }
        if !colors.is_empty()
            && (stream.peek_word().is_none() || stream.peek_token() == Some(&Token::Period))
        {
            return Ok(Some(vec![ContinuousModificationAst::SetColors(colors)]));
        }
        stream.restore(cp_article);
    }
    fn push_replacing_then_adding<T>(
        mods: &mut Vec<ContinuousModificationAst>,
        items: Vec<T>,
        set: fn(T) -> ContinuousModificationAst,
        add: fn(T) -> ContinuousModificationAst,
    ) {
        for (i, item) in items.into_iter().enumerate() {
            mods.push(if i == 0 { set(item) } else { add(item) });
        }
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
        } else if let Some(st) =
            crate::registry::lookup_or_capitalized_subtype(&lower, stream.peek_source())
        {
            subtypes.push(st);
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
    let artifact_creature = types.len() == 2
        && types.contains(&mtg_ir::card_type::CardType::Artifact)
        && types.contains(&mtg_ir::card_type::CardType::Creature)
        && colors.is_empty()
        && subtypes.is_empty();
    if additive || artifact_creature {
        mods.extend(colors.into_iter().map(ContinuousModificationAst::AddColor));
        mods.extend(types.into_iter().map(ContinuousModificationAst::AddType));
        mods.extend(
            subtypes
                .into_iter()
                .map(ContinuousModificationAst::AddSubtype),
        );
        return Ok(Some(mods));
    }
    let basic_land_types_only = !subtypes.is_empty()
        && colors.is_empty()
        && types.is_empty()
        && subtypes
            .iter()
            .all(|st| mtg_ir::BASIC_LAND_TYPES.contains(&st.as_str()));
    if basic_land_types_only {
        push_replacing_then_adding(
            &mut mods,
            subtypes,
            ContinuousModificationAst::SetSubtype,
            ContinuousModificationAst::AddSubtype,
        );
        return Ok(Some(mods));
    }
    if types.is_empty() && (colors.is_empty() || !subtypes.is_empty()) {
        stream.restore(cp);
        return Ok(None);
    }
    if !colors.is_empty() {
        mods.push(ContinuousModificationAst::SetColors(colors));
    }
    push_replacing_then_adding(
        &mut mods,
        types,
        ContinuousModificationAst::SetType,
        ContinuousModificationAst::AddType,
    );
    push_replacing_then_adding(
        &mut mods,
        subtypes,
        ContinuousModificationAst::SetSubtype,
        ContinuousModificationAst::AddSubtype,
    );
    if stream.match_word("with") {
        let pt = stream.match_word("base")
            && stream.match_word("power")
            && stream.match_word("and")
            && stream.match_word("toughness");
        let Some(Token::BasePt(p, t)) = stream.peek_token().cloned() else {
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

pub(crate) fn quote_ahead(stream: &TokenStream) -> bool {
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

pub(crate) fn static_clause_ahead(stream: &mut TokenStream) -> Result<bool, ParseError> {
    let cp = stream.checkpoint();
    let mut mods = Vec::new();
    let mut cond = None;
    let found = parse_static_clause(stream, &mut mods, &mut cond);
    stream.restore(cp);
    found
}

pub(crate) fn parse_static_clause(
    stream: &mut TokenStream,
    modifications: &mut Vec<ContinuousModificationAst>,
    condition: &mut Option<ConditionAst>,
) -> Result<bool, ParseError> {
    let cp = stream.checkpoint();

    if let Some(power) = crate::grammar::crews::crews_as(stream) {
        modifications.push(ContinuousModificationAst::CrewsAs(power));
        return Ok(true);
    }

    if let Some(as_though) = crate::grammar::as_though::parse_as_though(stream) {
        if as_though.this_turn {
            stream.restore(cp);
            return Ok(false);
        }
        modifications.extend(as_though.modifications);
        return Ok(true);
    }

    if stream.match_word("doesn't") {
        if stream.match_word("untap")
            && stream.match_word("during")
            && stream.match_word("your")
            && stream.match_word("untap")
            && stream.match_word("step")
        {
            modifications.push(ContinuousModificationAst::DoesntUntap);
            if condition.is_none() && stream.match_word("unless") {
                let unless = crate::grammar::condition::parse_condition(stream)?;
                *condition = Some(ConditionAst::Not(Box::new(unless)));
            }
            return Ok(true);
        }
        stream.restore(cp);
        return Ok(false);
    }

    if stream.match_word("can't") || stream.match_word("cannot") {
        if stream.match_word("attack") {
            if stream.match_word("you") {
                modifications.push(ContinuousModificationAst::CantAttackPlayer(SubjectAst::You));
            } else if stream.match_word("alone") {
                modifications.push(ContinuousModificationAst::CantAttackAlone);
            } else if (stream.match_word("or") || stream.match_word("and"))
                && stream.match_word("block")
            {
                modifications.push(ContinuousModificationAst::CantAttack);
                modifications.push(ContinuousModificationAst::CantBlock);
            } else if crate::grammar::crews::block_or_crew(stream) {
                modifications.push(ContinuousModificationAst::CantAttack);
                modifications.push(ContinuousModificationAst::CantBlock);
                modifications.push(ContinuousModificationAst::CantCrew);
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
        if stream.match_word("transform") {
            modifications.push(ContinuousModificationAst::CantTransform);
            return Ok(true);
        }
        if match_words(stream, &["be", "beamed", "up"]) {
            modifications.push(ContinuousModificationAst::CantBeBeamedUp);
            return Ok(true);
        }
        if stream.match_word("enter") {
            let _ = stream.match_word("the") && stream.match_word("battlefield");
            modifications.push(ContinuousModificationAst::CantEnterBattlefield);
            return Ok(true);
        }
        let cp_be = stream.checkpoint();
        if stream.match_word("be") && stream.match_word("countered") {
            modifications.push(ContinuousModificationAst::CantBeCountered);
            return Ok(true);
        }
        stream.restore(cp_be);
        if stream.match_word("be") && stream.match_word("copied") {
            modifications.push(ContinuousModificationAst::CantBeCopied);
            return Ok(true);
        }
        stream.restore(cp_be);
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
        let cp_counters = stream.checkpoint();
        if stream.match_word("have") {
            let cp_max = stream.checkpoint();
            if stream.match_word("more")
                && stream.match_word("than")
                && let Ok(ValueAst::Fixed(max)) = crate::grammar::object_phrase::parse_value(stream)
                && let Some(kind) = crate::grammar::object_phrase::parse_counter_kind(stream)
                && (stream.match_word("counters") || stream.match_word("counter"))
                && stream.match_word("on")
                && (stream.match_word("it")
                    || stream.match_word("them")
                    || stream.match_exact_token(&Token::SelfRef))
            {
                modifications.push(ContinuousModificationAst::CounterLimit {
                    counter: kind,
                    max: u32::try_from(max).unwrap_or(u32::MAX),
                });
                return Ok(true);
            }
            stream.restore(cp_max);
            let kind = crate::grammar::object_phrase::parse_counter_kind(stream);
            if (stream.match_word("counters") || stream.match_word("counter"))
                && stream.match_word("put")
                && stream.match_word("on")
                && (stream.match_word("it") || stream.match_word("them"))
            {
                modifications.push(ContinuousModificationAst::CantHaveCounters(kind));
                return Ok(true);
            }
        }
        stream.restore(cp_counters);
        if stream.match_word("have") {
            let _ = stream.match_word("or") && stream.match_word("gain");
            if let Some(kw) = crate::grammar::effect::pump::try_parse_next_keyword(stream) {
                modifications.push(ContinuousModificationAst::CantHaveKeyword(kw));
                return Ok(true);
            }
        }
        stream.restore(cp);
        return Ok(false);
    }

    if stream.match_word("blocks")
        && stream.match_word("each")
        && stream.match_word("combat")
        && stream.match_word("if")
        && stream.match_word("able")
    {
        modifications.push(ContinuousModificationAst::BlocksEachCombatIfAble);
        return Ok(true);
    }
    stream.restore(cp);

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

    if (stream.match_word("has") || stream.match_word("have"))
        && stream.match_word("all")
        && stream.match_word("abilities")
        && stream.match_word("of")
        && stream.match_word("ability")
        && stream.match_word("stickers")
        && stream.match_word("on")
        && stream.match_word("other")
        && stream.match_word("permanents")
        && stream.match_word("you")
        && stream.match_word("own")
    {
        modifications.push(ContinuousModificationAst::HasStickerAbilities);
        return Ok(true);
    }
    stream.restore(cp);

    if (stream.match_word("lose") || stream.match_word("loses"))
        && stream.match_word("all")
        && stream.match_word("abilities")
    {
        modifications.push(ContinuousModificationAst::LoseAllAbilities);
        return Ok(true);
    }
    stream.restore(cp);

    if (stream.match_word("lose") || stream.match_word("loses"))
        && let Some(kw) = crate::grammar::effect::pump::try_parse_next_keyword(stream)
    {
        modifications.push(ContinuousModificationAst::RemoveKeyword(kw));
        return Ok(true);
    }
    stream.restore(cp);

    if stream.match_word("get") || stream.match_word("gets") {
        if let Some(Token::PtModifier(p, t)) = stream.peek_token().cloned() {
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

    {
        let cp_full = stream.checkpoint();
        if (stream.match_word("has") || stream.match_word("have"))
            && stream.match_word("the")
            && stream.match_word("full")
            && stream.match_word("text")
            && stream.match_word("of")
            && stream.match_word("the")
            && stream.match_word("creature")
            && stream.match_word("card")
            && stream.match_word("on")
            && stream.match_word("top")
            && stream.match_word("of")
            && stream.match_word("your")
            && stream.match_word("graveyard")
        {
            modifications.push(ContinuousModificationAst::FullTextOfTopGraveyardCreature);
            return Ok(true);
        }
        stream.restore(cp_full);
        if (stream.match_word("has") || stream.match_word("have"))
            && stream.match_word("all")
            && stream.match_word("names")
            && stream.match_word("of")
            && stream.match_word("nonlegendary")
            && stream.match_word("creature")
            && stream.match_word("cards")
            && stream.match_word("in")
            && stream.match_word("addition")
            && stream.match_word("to")
            && stream.match_word("its")
            && stream.match_word("name")
        {
            modifications.push(ContinuousModificationAst::AllCreatureNames);
            return Ok(true);
        }
        stream.restore(cp_full);
        if (stream.match_word("has") || stream.match_word("have"))
            && stream.match_word("base")
            && stream.match_word("power")
            && stream.match_word("and")
            && stream.match_word("toughness")
            && let Some(Token::BasePt(p, t)) = stream.peek_token().cloned()
        {
            stream.next();
            modifications.push(ContinuousModificationAst::SetPt {
                power: ValueAst::Fixed(i64::from(p)),
                toughness: ValueAst::Fixed(i64::from(t)),
            });
            return Ok(true);
        }
        stream.restore(cp_full);
    }
    {
        let cp_base = stream.checkpoint();
        if (stream.match_word("have") || stream.match_word("has"))
            && stream.match_word("base")
            && stream.match_word("power")
            && stream.match_word("and")
            && stream.match_word("toughness")
        {
            if let Some(Token::BasePt(p, t)) = stream.peek_token().cloned() {
                stream.next();
                modifications.push(ContinuousModificationAst::SetPt {
                    power: ValueAst::Fixed(i64::from(p)),
                    toughness: ValueAst::Fixed(i64::from(t)),
                });
                return Ok(true);
            }
        }
        stream.restore(cp_base);
        if (stream.match_word("have") || stream.match_word("has"))
            && stream.match_word("base")
            && stream.match_word("power")
            && let Some(Token::Number(p)) = stream.peek_token().cloned()
        {
            stream.next();
            if stream.match_word("and")
                && stream.match_word("base")
                && stream.match_word("toughness")
                && let Some(Token::Number(t)) = stream.peek_token().cloned()
            {
                stream.next();
                modifications.push(ContinuousModificationAst::SetPt {
                    power: ValueAst::Fixed(p),
                    toughness: ValueAst::Fixed(t),
                });
                return Ok(true);
            }
        }
        stream.restore(cp_base);
    }

    if stream.match_word("have")
        || stream.match_word("has")
        || stream.match_word("gain")
        || stream.match_word("gains")
    {
        let quoted = quote_ahead(stream);
        match parse_grants(stream) {
            Ok(grants) => {
                modifications.extend(grants);
                if let Some(keep) = parse_protection_keep_rider(stream) {
                    modifications.push(ContinuousModificationAst::ProtectionKeep(keep));
                }
                return Ok(true);
            }
            Err(e) if quoted => return Err(e),
            Err(_) => {
                stream.restore(cp);
                return Ok(false);
            }
        }
    }

    if stream.match_word("isn't") || stream.match_word("aren't") {
        let _ = stream.match_word("a") || stream.match_word("an");
        if let Some(card_type) = stream
            .peek_word()
            .and_then(crate::registry::parse_card_type)
        {
            stream.next();
            if !matches!(stream.peek_token(), Some(Token::Word(w)) if w != "and") {
                modifications.push(ContinuousModificationAst::RemoveType(card_type));
                return Ok(true);
            }
        }
        stream.restore(cp);
        return Ok(false);
    }

    if stream.match_word("is") || stream.match_word("are") {
        if stream.match_word("every") && stream.match_word("creature") && stream.match_word("type")
        {
            modifications.push(ContinuousModificationAst::AllCreatureTypes);
            return Ok(true);
        }
        {
            let cp_copy = stream.checkpoint();
            let is_copy = (stream.match_word("a") && stream.match_word("copy"))
                || stream.match_word("copies");
            if is_copy
                && stream.match_word("of")
                && stream.match_word("the")
                && stream.match_word("chosen")
                && stream.peek_word().is_some()
            {
                stream.next();
                modifications.push(ContinuousModificationAst::CopyChosenObject);
                return Ok(true);
            }
            stream.restore(cp_copy);
        }
        {
            let mut colors = Vec::new();
            while let Some(word) = stream.peek_word() {
                let Some(c) = crate::registry::parse_color(&word.to_lowercase()) else {
                    break;
                };
                colors.push(c);
                stream.next();
                if !stream.match_word("and") {
                    break;
                }
            }
            if !colors.is_empty() && !matches!(stream.peek_token(), Some(Token::Word(_))) {
                modifications.push(ContinuousModificationAst::SetColors(colors));
                return Ok(true);
            }
            if !colors.is_empty() {
                stream.restore(cp);
                return Ok(false);
            }
        }
        if let Some(mods) = parse_type_change(stream)? {
            modifications.extend(mods);
            return Ok(true);
        }
        stream.restore(cp);
        return Ok(false);
    }

    if stream.match_word("cost") || stream.match_word("costs") {
        if let Some(Token::Mana(mc)) = stream.peek_token().cloned() {
            stream.next();
            if stream.match_word("less") {
                let _ = stream.match_word("to") && stream.match_word("cast");
                if mc.x > 0 {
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

const ONLY_ONCE: [mtg_ir::KeywordId; 2] = [mtg_ir::KeywordId::Exhaust, mtg_ir::KeywordId::PowerUp];

fn activate_again(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    let parsed = more_activations(stream);
    if parsed.is_none() {
        stream.restore(start);
    }
    parsed
}

fn more_activations(stream: &mut TokenStream) -> Option<AbilityAst> {
    let mut conditions = Vec::new();
    if match_words(stream, &["during", "your", "turn"]) {
        conditions.push(ConditionAst::YourTurn);
        stream.match_exact_token(&Token::Comma).then_some(())?;
    }
    if match_words(stream, &["as", "long", "as"]) {
        conditions.push(crate::grammar::condition::parse_condition(stream).ok()?);
        stream.match_exact_token(&Token::Comma).then_some(())?;
    }
    let as_unused = match_words(stream, &["you", "may", "activate"]);
    if !as_unused && !stream.match_word("each") {
        return None;
    }
    let keyword = ONLY_ONCE
        .into_iter()
        .find(|keyword| stream.match_word(keyword.name()))?;
    let rest: &[&str] = if as_unused {
        &[
            "abilities",
            "as",
            "though",
            "they",
            "haven't",
            "been",
            "activated",
        ]
    } else {
        &[
            "ability",
            "of",
            "permanents",
            "you",
            "control",
            "can",
            "be",
            "activated",
            "an",
            "additional",
            "time",
        ]
    };
    match_words(stream, rest).then_some(())?;
    let _ = stream.match_exact_token(&Token::Period);
    Some(AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst {
            determiner: None,
            adjectives: Vec::new(),
            head: HeadNounAst::Permanent,
            qualifiers: vec![QualifierAst::YouControl],
        },
        modifications: vec![ContinuousModificationAst::ActivateAgain {
            keyword,
            more: (!as_unused).then_some(1),
        }],
        condition: (!conditions.is_empty()).then_some(ConditionAst::All(conditions)),
        replacement: None,
    }))
}

fn plotting_costs(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    let named = match_words(
        stream,
        &["plotting", "cards", "from", "your", "hand", "costs"],
    );
    if let Some(Token::Mana(mana)) = stream.peek_token().cloned().filter(|_| named) {
        stream.next();
        let increase = stream.match_word("more");
        if (increase || stream.match_word("less"))
            && mana.x == 0
            && mana.mana_value() == mana.generic
        {
            let _ = stream.match_exact_token(&Token::Period);
            return Some(AbilityAst::Static(StaticAbilityAst {
                filter: NounPhraseAst::self_ref(),
                modifications: vec![ContinuousModificationAst::KeywordCostChange {
                    keyword: mtg_ir::KeywordId::Plot,
                    generic: mana.generic,
                    increase,
                    payer: mtg_ir::PlayerFilter::You,
                }],
                condition: None,
                replacement: None,
            }));
        }
    }
    stream.restore(start);
    None
}

fn parse_additional_count(stream: &mut TokenStream) -> Option<u32> {
    if stream.match_word("an") || stream.match_word("one") {
        return Some(1);
    }
    if stream.match_word("two") {
        return Some(2);
    }
    if stream.match_word("three") {
        return Some(3);
    }
    None
}
fn parse_spells_that_cannot_be_cast(stream: &mut TokenStream) -> Option<AbilityAst> {
    let cp = stream.checkpoint();
    let banned = parse_noun_phrase(stream).ok().filter(|spells| {
        spells.head == HeadNounAst::Spell
            && match_words(stream, &["can't", "be", "cast"])
            && stream.match_exact_token(&Token::Period)
            && !stream.has_more()
    });
    if banned.is_none() {
        stream.restore(cp);
    }
    Some(AbilityAst::Static(StaticAbilityAst {
        filter: banned?,
        modifications: vec![ContinuousModificationAst::CantCastSpells(
            mtg_ir::continuous::CastScope::Players,
        )],
        condition: None,
        replacement: None,
    }))
}

fn parse_cast_permission(stream: &mut TokenStream) -> Result<Option<AbilityAst>, ParseError> {
    use mtg_ir::continuous::CastScope;
    let cp = stream.checkpoint();
    let scope = if stream.match_word("players")
        || stream.match_word("each") && stream.match_word("player")
    {
        Some(CastScope::Players)
    } else if stream.match_word("your") && stream.match_word("opponents") {
        Some(CastScope::Opponents)
    } else if stream.match_word("you") && !matches!(stream.peek_word(), Some("may")) {
        Some(CastScope::Controller)
    } else {
        None
    };
    if let Some(scope) = scope {
        if (stream.match_word("can't") || stream.match_word("cannot")) && stream.match_word("cast")
        {
            if let Ok(np) = parse_noun_phrase(stream) {
                if np.head == HeadNounAst::Spell {
                    let mut condition = None;
                    if stream.match_word("as")
                        && stream.match_word("long")
                        && stream.match_word("as")
                    {
                        match parse_condition(stream) {
                            Ok(c) => condition = Some(c),
                            Err(_) => {
                                stream.restore(cp);
                                return Ok(None);
                            }
                        }
                    }
                    let _ = stream.match_exact_token(&Token::Period);
                    return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                        filter: np,
                        modifications: vec![ContinuousModificationAst::CantCastSpells(scope)],
                        condition,
                        replacement: None,
                    })));
                }
            }
        }
        stream.restore(cp);
        return Ok(None);
    }
    stream.restore(cp);
    if let Some(ban) = parse_spells_that_cannot_be_cast(stream) {
        return Ok(Some(ban));
    }
    if stream.match_word("you")
        && stream.match_word("may")
        && stream.match_word("spend")
        && stream.match_word("mana")
        && stream.match_word("as")
        && stream.match_word("though")
        && stream.match_word("it")
        && stream.match_word("were")
        && stream.match_word("mana")
        && stream.match_word("of")
        && stream.match_word("any")
        && stream.match_word("type")
        && stream.match_word("to")
        && stream.match_word("cast")
        && let Ok(np) = parse_noun_phrase(stream)
        && np.head == HeadNounAst::Spell
    {
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: np,
            modifications: vec![ContinuousModificationAst::SpendManaAsAnyType],
            condition: None,
            replacement: None,
        })));
    }
    stream.restore(cp);
    if let Some(np) = crate::grammar::cards_have::spells_you_cast(stream)
        && (stream.match_word("have") || stream.match_word("has") || stream.match_word("gain"))
        && let Some(gains) = crate::grammar::keyword_ability::spell_gains(stream)
    {
        let _ = match_words(stream, &["as", "you", "cast", "them"]);
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: np,
            modifications: vec![ContinuousModificationAst::SpellsCastGain(gains)],
            condition: None,
            replacement: None,
        })));
    }
    stream.restore(cp);
    if stream.match_word("you") && stream.match_word("may") && stream.match_word("cast") {
        let np = if stream.match_exact_token(&Token::SelfRef)
            || (stream.match_word("this") && stream.match_word("spell"))
        {
            Some(NounPhraseAst::self_ref())
        } else {
            parse_noun_phrase(stream)
                .ok()
                .filter(|np| np.head == HeadNounAst::Spell)
        };
        let cp_gy = stream.checkpoint();
        if let Some(np) = &np
            && np.head == HeadNounAst::Spell
            && stream.match_word("from")
            && stream.match_word("your")
            && stream.match_word("graveyard")
        {
            let _ = stream.match_exact_token(&Token::Period);
            let mut gains = Vec::new();
            let cp_gain = stream.checkpoint();
            if stream.match_word("if")
                && stream.match_word("you")
                && (stream.match_word("do")
                    || (stream.match_word("cast")
                        && stream.match_word("a")
                        && stream.match_word("spell")
                        && stream.match_word("this")
                        && stream.match_word("way")))
            {
                let _ = stream.match_exact_token(&Token::Comma);
                if stream.match_word("it") && stream.match_word("gains") {
                    let quoted = stream.match_exact_token(&Token::Symbol('"'));
                    if quoted
                        && let Ok(Some(AbilityAst::Triggered(ta))) =
                            crate::grammar::trigger::parse_triggered_line(stream)
                    {
                        let _ = stream.match_exact_token(&Token::Symbol('"'));
                        let _ = stream.match_exact_token(&Token::Period);
                        gains.push(ta);
                    }
                }
            }
            if gains.is_empty() {
                stream.restore(cp_gain);
            }
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: np.clone(),
                modifications: vec![ContinuousModificationAst::CastFromGraveyard { gains }],
                condition: None,
                replacement: None,
            })));
        }
        stream.restore(cp_gy);
        if let Some(np) = &np
            && stream.match_word("from")
            && stream.match_word("among")
        {
            let _ = stream.match_exact_token(&Token::Minus);
            let dashed = stream.match_word("face") && {
                let _ = stream.match_exact_token(&Token::Minus);
                stream.match_word("down")
            };
            if (dashed || stream.match_word("face-down"))
                && stream.match_word("cards")
                && stream.match_word("you")
                && stream.match_word("exiled")
            {
                let _ = stream.match_exact_token(&Token::Period);
                let mut modifications = vec![ContinuousModificationAst::CastFromFaceDownExile];
                let cp_if_you_do = stream.checkpoint();
                let mut delayed = None;
                if stream.match_word("if") && stream.match_word("you") && stream.match_word("do") {
                    let _ = stream.match_exact_token(&Token::Comma);
                    delayed = parse_replacement_delayed_trigger(stream);
                }
                if let Some(ability) = delayed {
                    modifications.push(
                        ContinuousModificationAst::DelayedWhenCastFromFaceDownExile(ability),
                    );
                } else {
                    stream.restore(cp_if_you_do);
                }
                return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                    filter: np.clone(),
                    modifications,
                    condition: None,
                    replacement: None,
                })));
            }
            stream.restore(cp);
            return Ok(None);
        }
        if let Some(np) = np
            && stream.match_word("as")
            && stream.match_word("though")
            && (stream.match_word("it") || stream.match_word("they"))
            && stream.match_word("had")
            && stream.match_word("flash")
        {
            let mut condition = None;
            if stream.match_word("if") {
                condition = Some(parse_condition(stream)?);
            }
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(Some(AbilityAst::Static(StaticAbilityAst {
                filter: np,
                modifications: vec![ContinuousModificationAst::CastAsThoughFlash],
                condition,
                replacement: None,
            })));
        }
    }
    stream.restore(cp);
    Ok(None)
}

fn parse_prevents_damage_of(stream: &mut TokenStream) -> Option<AbilityAst> {
    let cp = stream.checkpoint();
    let opens = [
        "prevent", "all", "damage", "that", "would", "be", "dealt", "by",
    ]
    .iter()
    .all(|word| stream.match_word(word));
    let source = if opens {
        parse_noun_phrase(stream).ok()
    } else {
        None
    };
    if source.is_none() || stream.peek_word().is_some() {
        stream.restore(cp);
        return None;
    }
    let _ = stream.match_exact_token(&Token::Period);
    Some(AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst::self_ref(),
        modifications: Vec::new(),
        condition: None,
        replacement: Some(ReplacementEffectAst {
            is_self: false,
            condition: None,
            kind: ReplacementKindAst::Damage {
                source_filter: source,
                target_filter: None,
                is_combat: None,
                modification: DamageModificationAst::PreventAll,
            },
        }),
    }))
}

fn parse_cast_only_during(stream: &mut TokenStream) -> Option<AbilityAst> {
    use mtg_ir::continuous::CastTiming;
    let cp = stream.checkpoint();
    if stream.match_word("cast")
        && (stream.match_exact_token(&Token::SelfRef) || stream.match_word("this"))
    {
        let _ = stream.match_word("spell");
        if stream.match_word("only") && stream.match_word("during") {
            let timing = if stream.match_word("combat") {
                Some(CastTiming::Combat)
            } else if stream.match_word("your") && stream.match_word("turn") {
                Some(CastTiming::YourTurn)
            } else if stream.match_word("an")
                && stream.match_word("opponent's")
                && stream.match_word("turn")
            {
                Some(CastTiming::OpponentsTurn)
            } else {
                None
            };
            if let Some(timing) = timing {
                let _ = stream.match_exact_token(&Token::Period);
                return Some(AbilityAst::Static(StaticAbilityAst {
                    filter: NounPhraseAst::self_ref(),
                    modifications: vec![ContinuousModificationAst::CastOnlyDuring(timing)],
                    condition: None,
                    replacement: None,
                }));
            }
        }
    }
    stream.restore(cp);
    None
}

fn parse_activation_cost_change(stream: &mut TokenStream) -> Option<AbilityAst> {
    let (filter, modification, this_turn) = parse_activation_cost_clause(stream)?;
    (!this_turn).then_some(AbilityAst::Static(StaticAbilityAst {
        filter,
        modifications: vec![modification],
        condition: None,
        replacement: None,
    }))
}

pub(crate) fn parse_activation_cost_effect(
    stream: &mut TokenStream,
) -> Option<(NounPhraseAst, ContinuousModificationAst)> {
    let (filter, modification, this_turn) = parse_activation_cost_clause(stream)?;
    this_turn.then_some((filter, modification))
}

fn parse_activation_cost_clause(
    stream: &mut TokenStream,
) -> Option<(NounPhraseAst, ContinuousModificationAst, bool)> {
    let cp = stream.checkpoint();
    let parsed = (|| {
        let equip_costs = match_words(stream, &["equip", "costs", "you", "pay"]);
        let equip = equip_costs || match_words(stream, &["equip", "abilities", "you", "activate"]);
        let cycling = !equip && match_words(stream, &["cycling", "abilities", "you", "activate"]);
        let ninjutsu = !equip
            && !cycling
            && match_words(stream, &["ninjutsu", "abilities", "you", "activate"]);
        let from_hand = cycling || ninjutsu;
        let once = ONLY_ONCE
            .into_iter()
            .find(|once| stream.match_word(once.name()));
        if once.is_some() && !stream.match_word("abilities") {
            return None;
        }
        if !equip
            && !from_hand
            && once.is_none()
            && !match_words(stream, &["activated", "abilities"])
        {
            return None;
        }
        let filter = if equip {
            let others = match_words(stream, &["of", "other", "equipment"]);
            NounPhraseAst {
                determiner: others.then_some(DeterminerAst::Other),
                adjectives: Vec::new(),
                head: HeadNounAst::Subtype("Equipment".to_string()),
                qualifiers: vec![QualifierAst::YouControl],
            }
        } else if from_hand {
            NounPhraseAst {
                determiner: None,
                adjectives: Vec::new(),
                head: HeadNounAst::Permanent,
                qualifiers: vec![QualifierAst::YouControl],
            }
        } else if stream.match_word("of") {
            parse_noun_phrase(stream).ok()?
        } else {
            NounPhraseAst {
                determiner: None,
                adjectives: Vec::new(),
                head: HeadNounAst::Permanent,
                qualifiers: Vec::new(),
            }
        };
        if !(stream.match_word("cost") || stream.match_word("costs")) {
            return None;
        }
        let Some(Token::Mana(mc)) = stream.peek_token().cloned() else {
            return None;
        };
        if mc.generic == 0 || mc.mana_value() != mc.generic || mc.x > 0 {
            return None;
        }
        stream.next();
        let increase = if stream.match_word("more") {
            true
        } else if stream.match_word("less") {
            false
        } else {
            return None;
        };
        if !equip_costs && !match_words(stream, &["to", "activate"]) {
            return None;
        }
        let this_turn = stream.match_word("this") && stream.match_word("turn");
        let except_mana = increase
            && stream.match_word("unless")
            && stream.match_word("they're")
            && stream.match_word("mana")
            && stream.match_word("abilities");
        let _ = stream.match_exact_token(&Token::Period);
        let cp_floor = stream.checkpoint();
        let floor_one = !increase
            && stream.match_word("this")
            && stream.match_word("effect")
            && (stream.match_word("can't") || stream.match_word("cannot"))
            && stream.match_word("reduce")
            && ((stream.match_word("the")
                && stream.match_word("mana")
                && stream.match_word("in")
                && stream.match_word("that")
                && stream.match_word("cost")
                && stream.match_word("to")
                && stream.match_word("less")
                && stream.match_word("than"))
                || ((stream.match_word("a")
                    || stream.match_word("that")
                    || stream.match_word("the"))
                    && stream.match_word("cost")
                    && stream.match_word("below")))
            && (stream.match_exact_token(&Token::Number(1)) || stream.match_word("one"))
            && stream.match_word("mana");
        if floor_one {
            let _ = stream.match_exact_token(&Token::Period);
        } else {
            stream.restore(cp_floor);
        }
        Some((
            filter,
            ContinuousModificationAst::ActivationCostChange {
                generic: mc.generic,
                increase,
                floor_one,
                except_mana,
                keyword: [
                    (equip, mtg_ir::KeywordId::Equip),
                    (cycling, mtg_ir::KeywordId::Cycling),
                    (ninjutsu, mtg_ir::KeywordId::Ninjutsu),
                ]
                .into_iter()
                .find_map(|(named, keyword)| named.then_some(keyword))
                .or(once),
            },
            this_turn,
        ))
    })();
    if parsed.is_none() {
        stream.restore(cp);
    }
    parsed
}

fn parse_cant_cycle(stream: &mut TokenStream) -> Option<AbilityAst> {
    if !match_words(stream, &["players", "can't", "cycle", "cards"]) {
        return None;
    }
    let _ = stream.match_exact_token(&Token::Period);
    Some(AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst {
            determiner: None,
            adjectives: Vec::new(),
            head: HeadNounAst::Permanent,
            qualifiers: Vec::new(),
        },
        modifications: vec![ContinuousModificationAst::CantActivateAbilities {
            except_mana: false,
            any_zone: true,
            keyword: Some(mtg_ir::KeywordId::Cycling),
        }],
        condition: None,
        replacement: None,
    }))
}

fn parse_keyword_cost_change(stream: &mut TokenStream) -> Option<AbilityAst> {
    let cp = stream.checkpoint();
    let parsed = (|| {
        let keyword = [
            mtg_ir::KeywordId::Blitz,
            mtg_ir::KeywordId::Buyback,
            mtg_ir::KeywordId::Dash,
            mtg_ir::KeywordId::Disturb,
            mtg_ir::KeywordId::Flashback,
            mtg_ir::KeywordId::Kicker,
            mtg_ir::KeywordId::Madness,
            mtg_ir::KeywordId::Morph,
        ];
        let _ = stream.match_word("all");
        let keyword = keyword
            .into_iter()
            .find(|keyword| stream.match_word(keyword.name()))?;
        if !stream.match_word("costs") {
            return None;
        }
        let payer = if match_words(stream, &["you", "pay"]) {
            mtg_ir::PlayerFilter::You
        } else if match_words(stream, &["your", "opponents", "pay"]) {
            mtg_ir::PlayerFilter::Opponent
        } else {
            mtg_ir::PlayerFilter::Any
        };
        if !stream.match_word("cost") {
            return None;
        }
        let Some(Token::Mana(mana)) = stream.peek_token().cloned() else {
            return None;
        };
        if mana.generic == 0 || mana.mana_value() != mana.generic || mana.x > 0 {
            return None;
        }
        stream.next();
        let increase = stream.match_word("more");
        if !increase && !stream.match_word("less") {
            return None;
        }
        let _ = stream.match_exact_token(&Token::Period);
        Some(AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst::self_ref(),
            modifications: vec![ContinuousModificationAst::KeywordCostChange {
                keyword,
                generic: mana.generic,
                increase,
                payer,
            }],
            condition: None,
            replacement: None,
        }))
    })();
    if parsed.is_none() {
        stream.restore(cp);
    }
    parsed
}

fn parse_loyalty_cost_change(stream: &mut TokenStream) -> Option<AbilityAst> {
    let cp = stream.checkpoint();
    let parsed = (|| {
        if !(stream.match_word("loyalty") && stream.match_word("abilities")) {
            return None;
        }
        let filter = if stream.match_word("of") {
            parse_noun_phrase(stream).ok()?
        } else {
            NounPhraseAst {
                determiner: None,
                adjectives: Vec::new(),
                head: HeadNounAst::Permanent,
                qualifiers: Vec::new(),
            }
        };
        if !((stream.match_word("cost") || stream.match_word("costs"))
            && stream.match_word("an")
            && stream.match_word("additional"))
        {
            return None;
        }
        let bracketed = stream.match_exact_token(&Token::Symbol('['));
        let sign = if stream.match_exact_token(&Token::Plus) {
            1
        } else if stream.match_exact_token(&Token::Minus) {
            -1
        } else {
            return None;
        };
        let Some(Token::Number(n)) = stream.peek_token() else {
            return None;
        };
        let n = *n;
        stream.next();
        if bracketed && !stream.match_exact_token(&Token::Symbol(']')) {
            return None;
        }
        if !(stream.match_word("to") && stream.match_word("activate")) {
            return None;
        }
        let _ = stream.match_exact_token(&Token::Period);
        Some(AbilityAst::Static(StaticAbilityAst {
            filter,
            modifications: vec![ContinuousModificationAst::LoyaltyCostChange { delta: sign * n }],
            condition: None,
            replacement: None,
        }))
    })();
    if parsed.is_none() {
        stream.restore(cp);
    }
    parsed
}
fn parse_additional_trigger(stream: &mut TokenStream) -> Option<AbilityAst> {
    let cp = stream.checkpoint();
    let parsed = (|| {
        if !stream.match_word("if") {
            return None;
        }
        let (filter, cause) = if stream.match_word("a")
            && stream.match_word("triggered")
            && stream.match_word("ability")
            && stream.match_word("of")
        {
            let np = parse_noun_phrase(stream).ok()?;
            if !stream.match_word("triggers") {
                return None;
            }
            (np, TriggerCauseAst::Any)
        } else {
            let np = parse_noun_phrase(stream).ok()?;
            let enters = if stream.match_word("entering") {
                let _ = stream.match_word("the") && stream.match_word("battlefield");
                true
            } else if stream.match_word("dying") {
                false
            } else {
                return None;
            };
            if !(stream.match_word("causes")
                && stream.match_word("a")
                && stream.match_word("triggered")
                && stream.match_word("ability")
                && stream.match_word("of"))
            {
                return None;
            }
            let who = parse_noun_phrase(stream).ok()?;
            if !(stream.match_word("to") && stream.match_word("trigger")) {
                return None;
            }
            let cause = if enters {
                TriggerCauseAst::Enters(np)
            } else {
                TriggerCauseAst::Dies(np)
            };
            (who, cause)
        };
        if !stream.match_exact_token(&Token::Comma) {
            return None;
        }
        if !((stream.match_word("that") && stream.match_word("ability")) || stream.match_word("it"))
        {
            return None;
        }
        if !(stream.match_word("triggers")
            && stream.match_word("an")
            && stream.match_word("additional")
            && stream.match_word("time"))
        {
            return None;
        }
        let _ = stream.match_exact_token(&Token::Period);
        Some(AbilityAst::Static(StaticAbilityAst {
            filter,
            modifications: vec![ContinuousModificationAst::TriggersAdditionalTime { cause }],
            condition: None,
            replacement: None,
        }))
    })();
    if parsed.is_none() {
        stream.restore(cp);
    }
    parsed
}

fn parse_replacement_delayed_trigger(stream: &mut TokenStream) -> Option<Box<TriggeredAbilityAst>> {
    let cp = stream.checkpoint();
    if let Ok(sentence) = crate::grammar::effect::parse_sentence(stream)
        && let [VerbAst::CreateDelayedTrigger { ability, .. }] = sentence.verbs.as_slice()
    {
        return Some(ability.clone());
    }
    stream.restore(cp);
    None
}
fn parse_die_modifier_static(stream: &mut TokenStream) -> Option<AbilityAst> {
    let cp = stream.checkpoint();
    let optional = stream.match_word("you") && stream.match_word("may");
    if !optional {
        stream.restore(cp);
    }

    let mut cost = Vec::new();
    if optional && stream.match_word("pay") {
        let mut parsed_cost = false;
        if let Some(Token::Mana(mc)) = stream.peek_token().cloned() {
            stream.next();
            cost.push(CostAst::Mana(mc));
            parsed_cost = true;
        } else if let Some(amt) = stream.peek_token().and_then(|t| t.as_amount()) {
            let cp_life = stream.checkpoint();
            stream.next();
            if stream.match_word("life") {
                cost.push(CostAst::PayLife(ValueAst::Fixed(amt)));
                parsed_cost = true;
            } else {
                stream.restore(cp_life);
            }
        }
        if !parsed_cost || !stream.match_word("to") {
            stream.restore(cp);
            return None;
        }
    }

    let modifier = if stream.match_word("reroll") {
        if !((stream.match_word("a") || stream.match_word("each"))
            && stream.match_word("die")
            && stream.match_word("you")
            && stream.match_word("roll"))
        {
            stream.restore(cp);
            return None;
        }
        mtg_ir::DieRollModifier::Reroll
    } else if stream.match_word("add") {
        let Some(amt) = stream.next().and_then(|t| t.token.as_amount()) else {
            stream.restore(cp);
            return None;
        };
        let Ok(delta) = i32::try_from(amt) else {
            stream.restore(cp);
            return None;
        };
        if !(stream.match_word("to")
            && stream.match_word("the")
            && stream.match_word("result")
            && stream.match_word("of")
            && (stream.match_word("a") || stream.match_word("each"))
            && stream.match_word("die")
            && stream.match_word("you")
            && stream.match_word("roll"))
        {
            stream.restore(cp);
            return None;
        }
        mtg_ir::DieRollModifier::Add(delta)
    } else if stream.match_word("subtract") {
        let Some(amt) = stream.next().and_then(|t| t.token.as_amount()) else {
            stream.restore(cp);
            return None;
        };
        let Ok(delta) = i32::try_from(amt) else {
            stream.restore(cp);
            return None;
        };
        if !(stream.match_word("from")
            && stream.match_word("the")
            && stream.match_word("result")
            && stream.match_word("of")
            && (stream.match_word("a") || stream.match_word("each"))
            && stream.match_word("die")
            && stream.match_word("you")
            && stream.match_word("roll"))
        {
            stream.restore(cp);
            return None;
        }
        mtg_ir::DieRollModifier::Add(-delta)
    } else {
        stream.restore(cp);
        return None;
    };

    let _ = stream.match_exact_token(&Token::Period);
    Some(AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst::self_ref(),
        modifications: Vec::new(),
        condition: None,
        replacement: Some(ReplacementEffectAst {
            is_self: false,
            condition: None,
            kind: ReplacementKindAst::DieRoll {
                player: SubjectAst::You,
                modifier,
                optional,
                cost,
            },
        }),
    }))
}

fn parse_filtered_card_name_choice(
    stream: &mut TokenStream,
) -> Result<Option<AsEntersChoice>, ParseError> {
    let cp = stream.checkpoint();
    if let Ok(np) = parse_noun_phrase(stream)
        && np.head == HeadNounAst::Card
        && stream.match_word("name")
    {
        let filter = crate::lower::lower_spell_filter(&np)?;
        let filter = match &filter {
            mtg_ir::Filter::And(parts) if parts.is_empty() => None,
            _ => Some(filter),
        };
        return Ok(Some(AsEntersChoice::CardName { filter }));
    }
    stream.restore(cp);
    Ok(None)
}

fn parse_characteristic_options_after_choose(
    stream: &mut TokenStream,
) -> Option<Vec<mtg_ir::replacement::EnterCharacteristicOption>> {
    let cp = stream.checkpoint();
    if stream.match_word("whether") {
        let _ = stream.match_exact_token(&Token::SelfRef)
            || stream.match_word("this")
            || stream.match_word("it");
        let _ = stream.match_word("creature");
        let _ = stream.match_word("enters");
        let _ = stream.match_word("is");
        let _ = stream.match_word("becomes");
        let _ = stream.match_word("as");
    }
    if let Some(opts) = parse_characteristic_options(stream) {
        return Some(opts);
    }
    stream.restore(cp);
    None
}

fn parse_characteristic_options(
    stream: &mut TokenStream,
) -> Option<Vec<mtg_ir::replacement::EnterCharacteristicOption>> {
    let cp = stream.checkpoint();
    let mut options = Vec::new();
    let Some(first) = parse_one_characteristic_option(stream) else {
        stream.restore(cp);
        return None;
    };
    options.push(first);
    loop {
        let cp_sep = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Comma);
        if !stream.match_word("or") {
            stream.restore(cp_sep);
            break;
        }
        let _ = stream.match_word("as");
        let Some(next) = parse_one_characteristic_option(stream) else {
            stream.restore(cp);
            return None;
        };
        options.push(next);
    }
    if options.len() >= 2 {
        Some(options)
    } else {
        stream.restore(cp);
        None
    }
}

fn parse_one_characteristic_option(
    stream: &mut TokenStream,
) -> Option<mtg_ir::replacement::EnterCharacteristicOption> {
    let cp = stream.checkpoint();
    let _ = stream.match_word("a") || stream.match_word("an");
    let (power, toughness) = match stream.peek_token() {
        Some(Token::BasePt(p, t)) => (*p, *t),
        _ => {
            stream.restore(cp);
            return None;
        }
    };
    stream.next();
    let mut colors = Vec::new();
    let mut subtypes = Vec::new();
    let mut keywords = Vec::new();
    loop {
        let cp_tok = stream.checkpoint();
        let Some(word) = stream.peek_word().map(str::to_lowercase) else {
            break;
        };
        if matches!(word.as_str(), "or" | "with") {
            if word == "with" {
                stream.next();
                if let Some(kw) = crate::grammar::effect::pump::try_parse_next_keyword(stream) {
                    if !keywords.contains(&kw) {
                        keywords.push(kw);
                    }
                    continue;
                }
                stream.restore(cp_tok);
            }
            break;
        }
        if word == "creature" {
            stream.next();
            continue;
        }
        if let Some(c) = crate::registry::parse_color(&word) {
            if !colors.contains(&c) {
                colors.push(c);
            }
            stream.next();
            continue;
        }
        if let Some(st) = crate::registry::lookup_subtype(&word) {
            if !subtypes
                .iter()
                .any(|s: &String| s.eq_ignore_ascii_case(&st))
            {
                subtypes.push(st);
            }
            stream.next();
            continue;
        }
        break;
    }
    Some(mtg_ir::replacement::EnterCharacteristicOption {
        power,
        toughness,
        colors,
        subtypes,
        keywords,
    })
}

fn parse_named_enter_choice(
    stream: &mut TokenStream,
) -> Result<Option<AsEntersChoice>, ParseError> {
    let start = stream.checkpoint();
    let phrases: [(&[&str], AsEntersChoice); 9] = [
        (&["a", "color"], AsEntersChoice::Color),
        (&["a", "player"], AsEntersChoice::Player),
        (&["an", "opponent"], AsEntersChoice::Opponent),
        (&["a", "card", "type"], AsEntersChoice::CardType),
        (&["any", "card", "type"], AsEntersChoice::CardType),
        (&["a", "creature", "type"], AsEntersChoice::CreatureType),
        (&["any", "creature", "type"], AsEntersChoice::CreatureType),
        (
            &["a", "card", "name"],
            AsEntersChoice::CardName { filter: None },
        ),
        (
            &["any", "card", "name"],
            AsEntersChoice::CardName { filter: None },
        ),
    ];
    for (words, choice) in phrases {
        if words.iter().all(|word| stream.match_word(word)) {
            return Ok(Some(choice));
        }
        stream.restore(start);
    }
    if let Some(choice) = parse_filtered_card_name_choice(stream)? {
        return Ok(Some(choice));
    }
    stream.restore(start);
    if let Some(options) = parse_characteristic_options_after_choose(stream) {
        return Ok(Some(AsEntersChoice::CharacteristicOptions {
            options,
            as_turned_face_up: false,
        }));
    }
    stream.restore(start);
    Ok(None)
}

fn parse_protection_keep_rider(
    stream: &mut TokenStream,
) -> Option<mtg_ir::keyword::ProtectionKeep> {
    let cp = stream.checkpoint();
    let _ = stream.match_exact_token(&Token::Period);
    if !(stream.match_word("this")
        && stream.match_word("effect")
        && (stream.match_word("doesn't")
            || stream.match_word("doesnt")
            || (stream.match_word("does") && stream.match_word("not")))
        && stream.match_word("remove"))
    {
        stream.restore(cp);
        return None;
    }
    let already_attached = [
        "auras",
        "and",
        "equipment",
        "you",
        "control",
        "that",
        "are",
        "already",
        "attached",
        "to",
    ];
    let keep =
        if stream.match_exact_token(&Token::SelfRef) || match_words(stream, &["this", "aura"]) {
            Some(mtg_ir::keyword::ProtectionKeep::SelfAura)
        } else if match_words(stream, &already_attached)
            && (stream.match_word("it") || match_words(stream, &["that", "creature"]))
        {
            Some(mtg_ir::keyword::ProtectionKeep::AlreadyAttachedControlled)
        } else if stream.match_word("auras") {
            Some(mtg_ir::keyword::ProtectionKeep::AllAuras)
        } else {
            None
        };
    if keep.is_none() {
        stream.restore(cp);
    }
    keep
}

fn discard_to_library_top(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    let mut says = |words: &str| {
        let found = words.split(' ').all(|word| stream.match_word(word));
        let _ = stream.match_exact_token(&Token::Comma) || stream.match_exact_token(&Token::Period);
        found
    };
    if !says("if an effect causes you to discard a card")
        || !says("discard it")
        || !says("but you may put it on top of your library instead")
    {
        stream.restore(start);
        return None;
    }
    let _ = says("of into your graveyard");
    Some(AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst::self_ref(),
        modifications: vec![ContinuousModificationAst::DiscardToLibraryTop],
        condition: None,
        replacement: None,
    }))
}

fn plot_on_library_top(stream: &mut TokenStream) -> Option<AbilityAst> {
    let start = stream.checkpoint();
    let mut says = |words: &str| {
        let found = words.split(' ').all(|word| stream.match_word(word));
        let _ = stream.match_exact_token(&Token::Period);
        found
    };
    if !says("the top card of your library has plot")
        || !says("the plot cost is equal to its mana cost")
    {
        stream.restore(start);
        return None;
    }
    Some(AbilityAst::Static(StaticAbilityAst {
        filter: NounPhraseAst::self_ref(),
        modifications: vec![ContinuousModificationAst::PlotOnLibraryTop],
        condition: None,
        replacement: None,
    }))
}

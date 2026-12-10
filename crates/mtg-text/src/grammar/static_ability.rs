//! Parser for static abilities and their continuous modifications.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::condition::parse_condition;
use crate::grammar::effect::grant::{parse_copy_exceptions, parse_grants};
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value_expression};
use crate::grammar::replacement::parse_enters_counters;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;
use mtg_ir::replacement::{AsEntersChoice, DrawReplacementAction};
use mtg_ir::zone::ZoneKind;

pub fn parse_static_line(stream: &mut TokenStream) -> Result<Option<AbilityAst>, ParseError> {
    if !stream.has_more() {
        return Ok(None);
    }

    let cp_start = stream.checkpoint();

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

    // 1-life. "Players can't pay life." (rule 614.17)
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

    // 1-gain. "Noncombat damage that would be dealt to you is prevented. You gain life equal to
    // the amount of damage prevented." (rule 615.5)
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

    // 1-redirect. "All damage that would be dealt to you is dealt to the source of the effect instead."
    // (rule 614.9)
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

    // 1-enter. "<Type> cards in graveyards can't enter the battlefield." (rule 614.17d)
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

    // 1-prevent. "Prevent all damage that <color> sources would deal to you." (rule 609.7c)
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

    // 1a. "Cast this spell only during combat." (rule 604.6)
    if let Some(ability) = parse_cast_only_during(stream) {
        return Ok(Some(ability));
    }

    // 1b. Permissions and prohibitions on casting (rules 601.3, 601.3b).
    if let Some(ability) = parse_cast_permission(stream)? {
        return Ok(Some(ability));
    }

    // 1c. "Activated abilities of <permanents> can't be activated [unless they're mana abilities]."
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
                    }],
                    condition: None,
                    replacement: None,
                })));
            }
        }
        stream.restore(cp_act);
    }

    // 1d. "Activated abilities [of <permanents>] cost {N} less/more to activate [unless
    // they're mana abilities]." (rules 602.1e and 602.4)
    if let Some(ability) = parse_activation_cost_change(stream) {
        return Ok(Some(ability));
    }

    // 1d2. "Loyalty abilities [of <permanents>] cost an additional [+N]/[-N] to activate."
    // (rules 606.5 and 606.6)
    if let Some(ability) = parse_loyalty_cost_change(stream) {
        return Ok(Some(ability));
    }

    // 1e. "If a triggered ability of <permanents> triggers, that ability triggers an additional
    // time." (rule 603.2d)
    if let Some(ability) = parse_additional_trigger(stream) {
        return Ok(Some(ability));
    }
    // 1b. "Before the game begins, choose a color for ~." (rule 903.4b)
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
        // "pay any amount of life." (rule 607.2g)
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
        // "exile any number of <cards> from your graveyard." (rule 614.13a)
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
        // "you may pay N life. [If you don't, it enters tapped.]" (rule 607.2g)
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
                // "choose a <permanent>" (rule 707.2c)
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
                // "choose <word> or <word>" (rule 607.2f)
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

    // 2a. "As ~ is turned face up, put N counters on it." (rule 708.11),
    // "As ~ is turned face up, choose <P/T> or <P/T>." (rule 208.2b) or
    // "As this Aura is turned face up, [you may] attach it to <noun>." (rules 303.4k, 614.1e)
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

    // 2a2. "~ enters as a <P/T ...> or as a <P/T ...>." (rule 208.2b)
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
            let mut exceptions = parse_copy_exceptions(stream)?;
            let _ = stream.match_exact_token(&Token::Period);
            // A triggered ability in the same paragraph is linked to the copy (rule 707.9g).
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

    // "You may play an additional land each turn." (rule 305.2)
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

    // "Creatures can't block unless their controller pays {N} for each creature they control
    // that's blocking." (rules 509.1d to 509.1f)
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

    // "Creatures can't attack you [or planeswalkers you control] unless their controller pays
    // {N} for each creature they control that's attacking [you]." (rules 508.1h to 508.1j)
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
            // "for each creature they control that's attacking you ..."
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

    // "You may cast instant cards from your graveyard." (rule 400.7g) and "You may play land
    // cards from your graveyard." (rule 400.7i)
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

    // The two statics of rule 401.5: the top card of the library is revealed, and its player
    // may cast spells from there.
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
                            delayed: None,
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
        // "If you tap a permanent for mana, it produces twice as much mana instead."
        // (rules 106.6a and 106.12b)
        let cp_mana = stream.checkpoint();
        if stream.match_word("if") && stream.match_word("you") && stream.match_word("tap") {
            let np = crate::grammar::object_phrase::parse_noun_phrase(stream)?;
            if stream.match_word("for") && stream.match_word("mana") {
                let _ = stream.match_exact_token(&Token::Comma);
                let _ = stream.match_word("it") && stream.match_word("produces");
                let multiplier = if stream.match_word("twice") {
                    Some(2)
                } else if stream.match_word("three") && stream.match_word("times") {
                    Some(3)
                } else {
                    None
                };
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
        // "If you would draw one or more cards, you draw that many cards plus one instead."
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
        // A replacement of paying life by exiling cards from the top of the library (rule 614.13b).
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
        // "If one or more counters would be put on a permanent you control, twice that many of
        // those counters are put on it instead." (rule 614.16)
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
        // "If a source you control would deal damage to <a player / an opponent>, it deals double
        // that damage instead." A source can be in any zone (rule 109.2c).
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
                                delayed: None,
                            },
                        }),
                    })));
                }
            }
        }
        stream.restore(cp_if6);

        // "If a card would be put into a graveyard from anywhere, exile it instead."
        let cp_card = stream.checkpoint();
        if stream.match_word("if")
            && stream.match_word("a")
            && stream.match_word("card")
            && stream.match_word("would")
            && stream.match_word("be")
            && stream.match_word("put")
            && stream.match_word("into")
            && stream.match_word("a")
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
                            filter: Some(NounPhraseAst::card()),
                            from: None,
                            to: ZoneKind::Graveyard,
                            replacement_to: ZoneKind::Exile,
                            delayed: None,
                        },
                    }),
                })));
            }
        }
        stream.restore(cp_card);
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

        // "If you/a player would flip a coin, ..." (rule 705.3)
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

    // A static line that turns the life lost to rad counters into life gained (rule 729.1a).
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

    // 3a. Die roll modifiers (rule 706.2, 706.2a, 706.2b):
    // - "You may [pay {N} to] reroll a die you roll."
    // - "You may [pay {N} to] add/subtract K to/from the result of a/each die you roll."
    // - "Add/Subtract K to/from the result of each die you roll."
    if let Some(ab) = parse_die_modifier_static(stream) {
        return Ok(Some(ab));
    }

    // 3b. "If X is 2 or less, it enters tapped."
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

    // "You may cast ~ from your graveyard [as long as <condition>]" (rule 113.6f)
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
                modifications: vec![ContinuousModificationAst::CastableFromGraveyard],
                condition,
                replacement: None,
            })));
        }
    }
    stream.restore(cp_cast_gy);

    // "Players can't gain life", "You can't lose life", "Your opponents can't gain life"
    // (rules 119.7, 119.8)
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

    // A static ability that lets the controller spend mana as any color (rule 118.14)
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

    // "You may reveal the first card you draw each turn as you draw it" (rule 121.9)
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

    // "If you would put one or more +1/+1 counters on a permanent, put twice that many
    // instead" (rule 122.6a)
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

    // "You have <keyword>": an ability that the player has (rule 113.1b)
    let cp_you_have = stream.checkpoint();
    if stream.match_word("you")
        && stream.match_word("have")
        && let Some(kw) = crate::grammar::effect::pump::try_parse_next_keyword(stream)
    {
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
    stream.restore(cp_you_have);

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

    // "As long as you're the monarch, creatures you control get +1/+1."
    let mut leading_condition = None;
    let cp_leading = stream.checkpoint();
    if stream.match_word("as") && stream.match_word("long") && stream.match_word("as") {
        match parse_condition(stream) {
            Ok(c) if stream.match_exact_token(&Token::Comma) => leading_condition = Some(c),
            _ => stream.restore(cp_leading),
        }
    } else {
        stream.restore(cp_leading);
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
    let mut condition = leading_condition;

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

/// Reads what happens instead of a life gain: "you gain that much life plus 1 instead", "you gain
/// twice (or double) that much life instead", or "you draw that many cards instead" (rule
/// 614.1a).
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

/// Reads what follows "is": "an Angel in addition to its other types", "an artifact in addition
/// to its other types", or "a blue Frog creature with base power and toughness 1/1". The first
/// adds to the object, the second sets what it is (rules 205.1a, 205.1b, 613.1d to 613.1e).
pub(crate) fn parse_type_change(
    stream: &mut TokenStream,
) -> Result<Option<Vec<ContinuousModificationAst>>, ParseError> {
    let cp = stream.checkpoint();
    let cp_article = stream.checkpoint();
    if !(stream.match_word("a") || stream.match_word("an")) {
        // "is blue" / "is red and green": the object has just those colors (rule 613.1e).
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
        // The article is missing when the subject is plural: "Creatures you control are
        // Newts."
        stream.restore(cp_article);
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
    // "becomes an artifact creature" keeps the old types too (rule 205.1b).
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
    // Setting a land's types to basic land types (rule 305.7) needs no card type.
    let basic_land_types_only = !subtypes.is_empty()
        && colors.is_empty()
        && types.is_empty()
        && subtypes
            .iter()
            .all(|st| mtg_ir::BASIC_LAND_TYPES.contains(&st.as_str()));
    if basic_land_types_only {
        for (i, st) in subtypes.into_iter().enumerate() {
            mods.push(if i == 0 {
                ContinuousModificationAst::SetSubtype(st)
            } else {
                ContinuousModificationAst::AddSubtype(st)
            });
        }
        return Ok(Some(mods));
    }
    // Setting what an object is needs a card type, so that the old ones are replaced. Colors
    // alone ("is blue") set only the colors.
    if types.is_empty() && (colors.is_empty() || !subtypes.is_empty()) {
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

/// Whether another clause about the subject of a static ability starts here.
pub(crate) fn static_clause_ahead(stream: &mut TokenStream) -> Result<bool, ParseError> {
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
pub(crate) fn parse_static_clause(
    stream: &mut TokenStream,
    modifications: &mut Vec<ContinuousModificationAst>,
    condition: &mut Option<ConditionAst>,
) -> Result<bool, ParseError> {
    let cp = stream.checkpoint();

    // "doesn't untap during your untap step" (rule 502.3)
    if stream.match_word("doesn't") {
        if stream.match_word("untap")
            && stream.match_word("during")
            && stream.match_word("your")
            && stream.match_word("untap")
            && stream.match_word("step")
        {
            modifications.push(ContinuousModificationAst::DoesntUntap);
            return Ok(true);
        }
        stream.restore(cp);
        return Ok(false);
    }

    // "can't" / "cannot"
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
        // "can't have counters put on it" and "can't have -1/-1 counters put on them" (rule 113.6i)
        let cp_counters = stream.checkpoint();
        if stream.match_word("have") {
            // "can't have more than three +1/+1 counters on it" (rule 122.4)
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
        // "can't have <keyword>" and "can't have or gain <keyword>" (rule 113.11)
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

    // "blocks each combat if able" (rule 509.1c)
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

    // "has all abilities of ability stickers on other permanents you own" (rule 123.7a)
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

    // "lose all abilities" / "loses all abilities"
    if (stream.match_word("lose") || stream.match_word("loses"))
        && stream.match_word("all")
        && stream.match_word("abilities")
    {
        modifications.push(ContinuousModificationAst::LoseAllAbilities);
        return Ok(true);
    }
    stream.restore(cp);

    // "lose <keyword>" / "loses <keyword>"
    if (stream.match_word("lose") || stream.match_word("loses"))
        && let Some(kw) = crate::grammar::effect::pump::try_parse_next_keyword(stream)
    {
        modifications.push(ContinuousModificationAst::RemoveKeyword(kw));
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

    // "has the full text of the creature card on top of your graveyard" (rule 612.6)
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
        // "has all names of nonlegendary creature cards in addition to its name" (rule 612.7)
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
        // "have base power and toughness 1/1" (rule 613.4b)
        if (stream.match_word("has") || stream.match_word("have"))
            && stream.match_word("base")
            && stream.match_word("power")
            && stream.match_word("and")
            && stream.match_word("toughness")
            && let Some(Token::Pt(p, t)) = stream.peek_token().cloned()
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
    // "has base power and toughness 1/1" (rule 613.4b)
    {
        let cp_base = stream.checkpoint();
        if (stream.match_word("have") || stream.match_word("has"))
            && stream.match_word("base")
            && stream.match_word("power")
            && stream.match_word("and")
            && stream.match_word("toughness")
        {
            if let Some(Token::Pt(p, t)) = stream.peek_token().cloned() {
                stream.next();
                modifications.push(ContinuousModificationAst::SetPt {
                    power: ValueAst::Fixed(i64::from(p)),
                    toughness: ValueAst::Fixed(i64::from(t)),
                });
                return Ok(true);
            }
        }
        stream.restore(cp_base);
        // The spelled-out form: "has base power 1 and base toughness 1".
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
        // "is a copy of the chosen creature" / "are copies of the chosen creature" (rule 707.2c)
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
        // "is white" / "are blue and red": the colors become exactly these (rule 613.1e)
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

/// "an" or a number word before "additional": how many more lands a player may play.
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
/// A prohibition on casting spells (players, opponents or you "can't cast" some spells), or a
/// permission to cast some spells "as though" they had flash (rules 601.3 and 601.3b). The filter
/// of the ability is the spells it is about.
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
                    // "... as long as you control a creature"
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
    // "You may spend mana as though it were mana of any type to cast <spells>." (rule 609.4b)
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
    // "<Spells> you cast have <keyword>." (rule 610.5)
    if let Ok(np) = parse_noun_phrase(stream)
        && np.head == HeadNounAst::Spell
        && (stream.match_word("have") || stream.match_word("has"))
        && let Some(keyword) = crate::grammar::effect::pump::try_parse_next_keyword(stream)
    {
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: np,
            modifications: vec![ContinuousModificationAst::SpellsCastGainKeyword(keyword)],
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
        // "You may cast <spells> from your graveyard. If you cast a spell this way, it gains
        // "<triggered ability>"." (rule 611.3d)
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
                // "If you do, at the beginning of the next end step, ..." (rule 603.7g).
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

/// "Cast this spell only during combat / your turn / an opponent's turn."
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

/// "Activated abilities [of <permanents>] cost {N} less/more to activate", with an optional
/// mana-ability exception on increases and an optional minimum of one mana on reductions.
fn parse_activation_cost_change(stream: &mut TokenStream) -> Option<AbilityAst> {
    let (filter, modification, this_turn) = parse_activation_cost_clause(stream)?;
    (!this_turn).then_some(AbilityAst::Static(StaticAbilityAst {
        filter,
        modifications: vec![modification],
        condition: None,
        replacement: None,
    }))
}

/// The same clause as an effect: "Activated abilities of <permanents> cost {N} less to
/// activate this turn." The permanents and the change.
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
        if !(stream.match_word("activated") && stream.match_word("abilities")) {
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
        if !(stream.match_word("to") && stream.match_word("activate")) {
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
            },
            this_turn,
        ))
    })();
    if parsed.is_none() {
        stream.restore(cp);
    }
    parsed
}

/// "Loyalty abilities [of <permanents>] cost an additional [+N]/[-N] to activate."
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
/// and "If <objects> entering [the battlefield] / dying causes a triggered ability of
/// <permanents> to trigger, that ability triggers an additional time." (rule 603.2d)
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

/// The "At the beginning of the next end step, ..." sentence that follows a replacement
/// effect and sets up a delayed triggered ability when the replacement applies (rule 603.7f).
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
/// Parses static die-roll modifiers (rules 706.2, 706.2a, 706.2b):
/// - "You may [pay {N} to] reroll a die you roll."
/// - "You may [pay {N} to] add/subtract K to/from the result of a/each die you roll."
/// - "Add/Subtract K to/from the result of each die you roll."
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

/// Parses "<a/an> <card adjectives> card name" after "choose" (rule 201.4a).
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

/// Parses characteristic options after "choose", including optional "whether ~ enters as"
/// or "whether it is" (rule 208.2b).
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

/// Parses two or more P/T (and optional color/subtype/keyword) options separated by "or"
/// (rule 208.2b).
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
        Some(Token::Pt(p, t)) => (*p, *t),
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

/// The kinds of thing "as this enters, choose ..." can name, apart from a list of words. The
/// stream stays where it was when none of them follows.
fn parse_named_enter_choice(
    stream: &mut TokenStream,
) -> Result<Option<AsEntersChoice>, ParseError> {
    let start = stream.checkpoint();
    let phrases: [(&[&str], AsEntersChoice); 8] = [
        (&["a", "color"], AsEntersChoice::Color),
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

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
        && stream.match_word("cards")
        && stream.match_word("from")
        && stream.match_word("your")
        && stream.match_word("graveyard")
    {
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(Some(AbilityAst::Static(StaticAbilityAst {
            filter: NounPhraseAst::self_ref(),
            modifications: vec![ContinuousModificationAst::MayCastFromGraveyard(card_type)],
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

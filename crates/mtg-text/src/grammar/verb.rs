//! Parser for verbs and effect clauses.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::noun_phrase::{parse_noun_phrase, parse_value};
use crate::grammar::stream::TokenStream;
use crate::registry::*;
use crate::tokenize::Token;
use mtg_ir::card_type::CardType;
use mtg_ir::mana::ManaColor;
use mtg_ir::mana_production::ChoiceMode;
use mtg_ir::obj_ref::CounterKind;

pub fn parse_verb_clause(stream: &mut TokenStream) -> Result<VerbAst, ParseError> {
    let cp = stream.checkpoint();

    // Check for leading subject (e.g. "Its controller", "You", "Target player", "~")
    let (subject, has_explicit_subject) = try_parse_subject(stream);
    let _ = stream.match_word("may");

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
        return Ok(VerbAst::Exile { target });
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
        let target = parse_noun_phrase(stream)?;
        return Ok(VerbAst::CounterSpell { target });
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
            let _ = stream.match_word("of");
            let target = parse_noun_phrase(stream)?;
            let duration = if stream.match_word("until")
                && stream.match_word("end")
                && stream.match_word("of")
                && stream.match_word("turn")
            {
                DurationAst::UntilEndOfTurn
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
        let target = parse_noun_phrase(stream)?;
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
                let tgt = parse_noun_phrase(stream)?;
                let _ = stream.match_word("this") && stream.match_word("turn");
                return Ok(VerbAst::CreateReplacement {
                    replacement: ReplacementEffectAst {
                        is_self: false,
                        kind: ReplacementKindAst::Damage {
                            source_filter: None,
                            target_filter: Some(DamageTargetFilterAst::Creature(Some(tgt))),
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
                return parse_pump_and_keywords(stream, np);
            }
        }
    }

    stream.restore(cp);
    Err(ParseError::Unparsed(stream.remaining_span()))
}

pub fn try_parse_subject(stream: &mut TokenStream) -> (SubjectAst, bool) {
    if stream.match_word("you") {
        return (SubjectAst::You, true);
    }
    let cp_its = stream.checkpoint();
    if stream.match_word("its") && stream.match_word("controller") {
        return (SubjectAst::ItsController, true);
    }
    stream.restore(cp_its);

    let cp_tp = stream.checkpoint();
    if stream.match_word("that") && stream.match_word("player") {
        return (SubjectAst::ThatPlayer, true);
    }
    stream.restore(cp_tp);

    let cp_that = stream.checkpoint();
    if stream.match_word("that")
        && (stream.match_word("creature's")
            || stream.match_word("permanent's")
            || stream.match_word("spell's"))
        && stream.match_word("controller")
    {
        return (SubjectAst::ItsController, true);
    }
    stream.restore(cp_that);
    if stream.match_exact_token(&Token::SelfRef) {
        return (SubjectAst::SelfToken, true);
    }
    let cp_target = stream.checkpoint();
    if stream.match_word("target") {
        if stream.match_word("player") {
            return (
                SubjectAst::TargetPlayer(Box::new(NounPhraseAst {
                    determiner: Some(DeterminerAst::Target),
                    adjectives: Vec::new(),
                    head: HeadNounAst::Player,
                    qualifiers: Vec::new(),
                })),
                true,
            );
        }
        if stream.match_word("opponent") {
            return (SubjectAst::TargetOpponent, true);
        }
        stream.restore(cp_target);
    }
    let cp_each = stream.checkpoint();
    if stream.match_word("each") {
        if stream.match_word("player") {
            return (SubjectAst::EachPlayer, true);
        }
        if stream.match_word("opponent") {
            return (SubjectAst::EachOpponent, true);
        }
        stream.restore(cp_each);
    }

    (SubjectAst::You, false)
}

fn parse_create_token(
    stream: &mut TokenStream,
    default_player: SubjectAst,
) -> Result<VerbAst, ParseError> {
    // Examples:
    // "a 3/3 green Beast creature token"
    // "two 1/1 white Soldier creature tokens with vigilance"
    // "a token that's a copy of target creature, except it has haste"
    let count = parse_value(stream)?;

    let cp_token_copy = stream.checkpoint();
    let is_tokens = stream.match_word("token") || stream.match_word("tokens");
    let is_that = if stream.match_word("that's") {
        true
    } else if stream.match_word("that") {
        stream.match_word("is") || stream.match_word("are")
    } else {
        false
    };
    let _ = stream.match_word("a");
    let is_copy = stream.match_word("copy") || stream.match_word("copies");
    let is_of = stream.match_word("of");

    if is_tokens && is_that && is_copy && is_of {
        let target = parse_noun_phrase(stream)?;
        let mut exceptions = Vec::new();
        let cp_ex = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Comma);
        if stream.match_word("except") {
            let _ = stream.match_word("it") && stream.match_word("has");
            while let Some(kw) = try_parse_next_keyword(stream) {
                exceptions.push(ContinuousModificationAst::AddKeyword(kw));
                let _ = stream.match_word("and") || stream.match_exact_token(&Token::Comma);
            }
        } else {
            stream.restore(cp_ex);
        }
        let _ = stream.match_exact_token(&Token::Period);
        return Ok(VerbAst::CreateTokenCopy {
            target,
            count,
            exceptions,
            player: default_player,
        });
    }
    stream.restore(cp_token_copy);

    // Next token is usually P/T: e.g. 3/3, 1/1
    let (power, toughness) = if let Some(Token::Pt(p, t)) = stream.peek_token() {
        let p_val = *p;
        let t_val = *t;
        stream.next();
        (p_val, t_val)
    } else {
        (0, 0)
    };

    // Colors, card types and subtypes, in any order, joined by "and" or commas
    let mut colors = Vec::new();
    let mut subtypes = Vec::new();
    let mut card_types = Vec::new();
    let mut keywords = Vec::new();

    loop {
        if stream.match_word("token") || stream.match_word("tokens") {
            break;
        }
        if stream.match_word("and") || stream.match_exact_token(&Token::Comma) {
            continue;
        }
        let Some(word) = stream.peek_word() else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        };
        let w_lower = word.to_lowercase();
        if let Some(c) = parse_color(&w_lower) {
            if !colors.contains(&c) {
                colors.push(c);
            }
        } else if w_lower == "colorless" {
            // No colors.
        } else if let Some(ct) = parse_card_type(&w_lower) {
            if !card_types.contains(&ct) {
                card_types.push(ct);
            }
        } else if !w_lower.chars().all(|c| c.is_alphabetic() || c == '-') {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        } else {
            // Between the colors and the word "token" a word can only be a subtype. The
            // registry spells it; a token type that no card has yet is capitalized as written.
            subtypes.push(lookup_subtype(&w_lower).unwrap_or_else(|| capitalize(&w_lower)));
        }
        stream.next();
    }

    if card_types.is_empty() {
        card_types.push(CardType::Creature);
    }

    // Optional "with <keywords>" joined by "and" and commas
    if stream.match_word("with") {
        while let Some(kw) = try_parse_next_keyword(stream) {
            keywords.push(kw);
            let _ = stream.match_word("and") || stream.match_exact_token(&Token::Comma);
        }
        if keywords.is_empty() {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
    }

    // Optional "under its controller's control" or "under your control"
    let mut player = default_player;
    if stream.match_word("under") {
        if stream.match_word("its")
            && (stream.match_word("controller's") || stream.match_word("controllers"))
            && stream.match_word("control")
        {
            player = SubjectAst::ItsController;
        } else if stream.match_word("your") && stream.match_word("control") {
            player = SubjectAst::You;
        } else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
    }

    Ok(VerbAst::CreateToken {
        count,
        power,
        toughness,
        colors,
        subtypes,
        card_types,
        keywords,
        name: None,
        player,
    })
}

fn parse_put_counters(stream: &mut TokenStream) -> Result<VerbAst, ParseError> {
    // Example: "Put a +1/+1 counter on target creature"
    let count = parse_value(stream)?;
    let counter_kind = if let Some(Token::Pt(1, 1)) = stream.peek_token() {
        stream.next();
        CounterKind::P1P1
    } else if let Some(Token::Pt(-1, -1)) = stream.peek_token() {
        stream.next();
        CounterKind::M1M1
    } else if stream.match_word("+1/+1") {
        CounterKind::P1P1
    } else if stream.match_word("-1/-1") {
        CounterKind::M1M1
    } else {
        return Err(ParseError::Unparsed(stream.remaining_span()));
    };

    let _ = stream.match_word("counters") || stream.match_word("counter");
    let _ = stream.match_word("on");
    let target = parse_noun_phrase(stream)?;

    Ok(VerbAst::PutCounters {
        target,
        counter: counter_kind,
        count,
    })
}

/// The five colors, in order.
fn any_color_options() -> Vec<ManaColor> {
    vec![
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ]
}

/// Reads mana color symbols joined by "or", "and/or", "and" and commas: "{R} or {G}".
fn parse_symbol_options(stream: &mut TokenStream) -> Vec<ManaColor> {
    let mut options: Vec<ManaColor> = Vec::new();
    loop {
        let Some(Token::Mana(cost)) = stream.peek_token() else {
            break;
        };
        for col in cost.colors() {
            if let Some(mc) = col.to_mana_color()
                && !options.contains(&mc)
            {
                options.push(mc);
            }
        }
        stream.next();
        let cp = stream.checkpoint();
        let comma = stream.match_exact_token(&Token::Comma);
        let and = stream.match_word("and") || stream.match_word("and/or");
        let or = stream.match_word("or");
        let joined = comma || and || or;
        if !joined || !matches!(stream.peek_token(), Some(Token::Mana(_))) {
            stream.restore(cp);
            break;
        }
    }
    options
}

/// Parses what follows "Add": one general mana production.
///
/// - concrete symbols: "{B}{B}{B}"
/// - a choice of symbols: "{R} or {G}"
/// - "one mana of any color", "three mana of any one color"
/// - "two mana in any combination of colors", "... of {R} and/or {G}"
fn parse_add_mana(stream: &mut TokenStream, player: SubjectAst) -> Result<VerbAst, ParseError> {
    if let Some(Token::Mana(cost)) = stream.peek_token() {
        let cost = cost.clone();
        let cp = stream.checkpoint();
        let options = parse_symbol_options(stream);
        if options.len() > 1 {
            return Ok(VerbAst::AddMana {
                player,
                production: ManaProductionAst::Flexible {
                    amount: ValueAst::Fixed(1),
                    options,
                    mode: ChoiceMode::AnyCombination,
                },
            });
        }
        stream.restore(cp);
        stream.next();
        return Ok(VerbAst::AddMana {
            player,
            production: ManaProductionAst::Fixed(cost),
        });
    }

    let amount = parse_value(stream)?;
    let _ = stream.match_word("mana");

    if stream.match_word("of") && stream.match_word("any") {
        let mode = if stream.match_exact_token(&Token::Number(1)) {
            ChoiceMode::Same
        } else {
            ChoiceMode::AnyCombination
        };
        if stream.match_word("color") {
            return Ok(VerbAst::AddMana {
                player,
                production: ManaProductionAst::Flexible {
                    amount,
                    options: any_color_options(),
                    mode,
                },
            });
        }
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }

    if stream.match_word("in")
        && stream.match_word("any")
        && stream.match_word("combination")
        && stream.match_word("of")
    {
        if stream.match_word("colors") {
            return Ok(VerbAst::AddMana {
                player,
                production: ManaProductionAst::Flexible {
                    amount,
                    options: any_color_options(),
                    mode: ChoiceMode::AnyCombination,
                },
            });
        }
        let options = parse_symbol_options(stream);
        if !options.is_empty() {
            return Ok(VerbAst::AddMana {
                player,
                production: ManaProductionAst::Flexible {
                    amount,
                    options,
                    mode: ChoiceMode::AnyCombination,
                },
            });
        }
    }

    Err(ParseError::Unparsed(stream.remaining_span()))
}

fn parse_pump_and_keywords(
    stream: &mut TokenStream,
    target: NounPhraseAst,
) -> Result<VerbAst, ParseError> {
    let mut power_mod = 0i32;
    let mut toughness_mod = 0i32;
    let mut keywords = Vec::new();
    let mut has_duration = false;

    while stream.has_more() {
        if stream.match_word("until") && stream.match_word("end") {
            let _ = stream.match_word("of") && stream.match_word("turn");
            has_duration = true;
            break;
        }

        let _ = stream.match_word("and");

        if stream.match_word("gets") || stream.match_word("get") {
            if let Some(Token::Pt(p, t)) = stream.peek_token() {
                power_mod = *p;
                toughness_mod = *t;
                stream.next();
                continue;
            }
        }

        if stream.match_word("gains") || stream.match_word("gain") {
            let cp_quote = stream.checkpoint();
            let has_quote = stream.peek_token() == Some(&Token::Symbol('"'))
                || stream.peek_token() == Some(&Token::Symbol('\''));
            if has_quote {
                stream.next();
            }
            if let Some(w) = stream.peek_word() {
                let w_lower = w.to_lowercase();
                if w_lower == "whenever" || w_lower == "when" || w_lower == "at" {
                    if let Ok(Some(AbilityAst::Triggered(ta))) =
                        crate::grammar::sentence::parse_triggered_line(stream)
                    {
                        if has_quote {
                            let _ = stream.match_exact_token(&Token::Symbol('"'))
                                || stream.match_exact_token(&Token::Symbol('\''));
                        }
                        if stream.match_word("until") && stream.match_word("end") {
                            let _ = stream.match_word("of") && stream.match_word("turn");
                        }
                        return Ok(VerbAst::GrantTrigger {
                            target,
                            ability: Box::new(ta),
                            until_end_of_turn: true,
                        });
                    }
                }
            }
            stream.restore(cp_quote);

            while stream.has_more() {
                if stream.peek_word() == Some("until") {
                    break;
                }
                if let Some(kw) = try_parse_next_keyword(stream) {
                    keywords.push(kw);
                    let _ = stream.match_word("and") || stream.match_exact_token(&Token::Comma);
                    continue;
                }
                break;
            }
            continue;
        }

        // Keyword directly after pump
        if stream.peek_word() != Some("until") {
            if let Some(kw) = try_parse_next_keyword(stream) {
                keywords.push(kw);
                continue;
            }
        }

        break;
    }

    // Only "until end of turn" effects are modeled, so the duration is required.
    if !has_duration {
        return Err(ParseError::Unparsed(
            "Pump without \"until end of turn\"".to_string(),
        ));
    }

    Ok(VerbAst::PumpAndKeywords {
        target,
        power_mod,
        toughness_mod,
        keywords,
        duration: DurationAst::UntilEndOfTurn,
    })
}

pub fn try_parse_next_keyword(stream: &mut TokenStream) -> Option<mtg_ir::keyword::KeywordId> {
    if let Some(w1) = stream.peek_word() {
        let w1_lower = w1.to_lowercase();
        if let Some(w2_tok) = stream.peek_at(1) {
            if let Token::Word(w2) = &w2_tok.token {
                let combined = format!("{} {}", w1_lower, w2.to_lowercase());
                if let Some(kw) = parse_keyword(&combined) {
                    stream.next();
                    stream.next();
                    return Some(kw);
                }
            }
        }
        if let Some(kw) = parse_keyword(&w1_lower) {
            stream.next();
            return Some(kw);
        }
    }
    None
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

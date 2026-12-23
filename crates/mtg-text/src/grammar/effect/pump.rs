use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::keyword_ability::parse_keyword_abilities;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

pub(crate) fn parse_pump_and_keywords(
    stream: &mut TokenStream,
    target: NounPhraseAst,
    start_pos: usize,
) -> Result<VerbAst, ParseError> {
    let mut power_mod = 0i32;
    let mut toughness_mod = 0i32;
    let mut keywords = Vec::new();
    let mut abilities = Vec::new();
    let mut has_duration = false;
    let mut duration = DurationAst::UntilEndOfTurn;
    let mut x_pt: Option<(i32, bool, i32, bool)> = None;

    while stream.has_more() {
        let cp_dur = stream.checkpoint();
        if stream.match_word("until") && stream.match_word("end") {
            let _ = stream.match_word("of") && stream.match_word("turn");
            has_duration = true;
            duration = DurationAst::UntilEndOfTurn;
            break;
        }
        stream.restore(cp_dur);
        let cp_dur = stream.checkpoint();
        if stream.match_word("until")
            && stream.match_word("your")
            && stream.match_word("next")
            && stream.match_word("turn")
        {
            has_duration = true;
            duration = DurationAst::UntilYourNextTurn;
            break;
        }
        stream.restore(cp_dur);

        let _ = stream.match_word("and");

        if stream.match_word("gets") || stream.match_word("get") {
            if let Some(Token::PtX {
                power,
                power_is_x,
                toughness,
                toughness_is_x,
            }) = stream.peek_token()
            {
                x_pt = Some((*power, *power_is_x, *toughness, *toughness_is_x));
                stream.next();
                continue;
            }
            if let Some(Token::PtModifier(p, t)) = stream.peek_token() {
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
                        crate::grammar::trigger::parse_triggered_line(stream)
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

            if let Some(ability) = crate::grammar::effect::grant::try_parse_granted_ability(stream)?
            {
                if stream.match_word("until") && stream.match_word("end") {
                    let _ = stream.match_word("of") && stream.match_word("turn");
                    return Ok(VerbAst::Restrict {
                        target,
                        modifications: vec![ContinuousModificationAst::AddAbility(Box::new(
                            ability,
                        ))],
                        duration: DurationAst::UntilEndOfTurn,
                    });
                }
                return Err(ParseError::Unparsed(stream.remaining_span()));
            }

            while stream.has_more() {
                if stream.peek_word() == Some("until") {
                    break;
                }
                if let Some(kas) = parse_keyword_abilities(stream) {
                    abilities.extend(kas);
                    let _ = stream.match_word("and") || stream.match_exact_token(&Token::Comma);
                    continue;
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

        if stream.peek_word() != Some("until") {
            if let Some(more) = parse_keyword_abilities(stream) {
                abilities.extend(more);
                continue;
            }
            if let Some(kw) = try_parse_next_keyword(stream) {
                keywords.push(kw);
                continue;
            }
        }

        break;
    }

    if !has_duration {
        let clause = stream.slice_from(start_pos);
        let msg = if clause.is_empty() {
            "pump without \"until end of turn\"".to_string()
        } else {
            format!("pump without \"until end of turn\": \"{clause}\"")
        };
        return Err(ParseError::Unparsed(msg));
    }

    let mut also = Vec::new();
    if duration == DurationAst::UntilEndOfTurn {
        let cp_also = stream.checkpoint();
        match stream
            .match_word("and")
            .then(|| crate::grammar::as_though::parse_as_though(stream))
            .flatten()
        {
            Some(as_though) if as_though.this_turn => also = as_though.modifications,
            _ => stream.restore(cp_also),
        }
    }

    if let Some((power, power_is_x, toughness, toughness_is_x)) = x_pt {
        if !also.is_empty()
            || !keywords.is_empty()
            || !abilities.is_empty()
            || power_mod != 0
            || toughness_mod != 0
        {
            return Err(ParseError::Unparsed(
                "pump with X and other changes".to_string(),
            ));
        }
        return Ok(VerbAst::PumpByX {
            target,
            power,
            power_is_x,
            toughness,
            toughness_is_x,
        });
    }

    if !abilities.is_empty() || !also.is_empty() {
        let mut modifications = Vec::new();
        if power_mod != 0 || toughness_mod != 0 {
            modifications.push(ContinuousModificationAst::ModifyPt {
                power: power_mod,
                toughness: toughness_mod,
            });
        }
        modifications.extend(
            keywords
                .into_iter()
                .map(ContinuousModificationAst::AddKeyword),
        );
        modifications.extend(abilities.into_iter().map(|ability| {
            ContinuousModificationAst::AddAbility(Box::new(AbilityAst::Keyword(ability)))
        }));
        modifications.extend(also);
        return Ok(VerbAst::Restrict {
            target,
            modifications,
            duration,
        });
    }

    Ok(VerbAst::PumpAndKeywords {
        target,
        power_mod,
        toughness_mod,
        keywords,
        duration,
    })
}

pub fn try_parse_next_keyword(stream: &mut TokenStream) -> Option<mtg_ir::keyword::KeywordId> {
    let start = stream.checkpoint();
    let keyword = crate::grammar::keyword_ability::keyword_name(stream);
    if keyword.is_none_or(|keyword| keyword.is_word()) {
        return keyword;
    }
    stream.restore(start);
    None
}

//! Parser for conditions: "as long as", "unless" and "if".

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

/// Parses a condition after "as long as", "unless" or "if".
pub fn parse_condition(stream: &mut TokenStream) -> Result<ConditionAst, ParseError> {
    let cp = stream.checkpoint();

    // "it's your turn"
    if stream.match_word("it's") || (stream.match_word("it") && stream.match_word("is")) {
        if stream.match_word("your") && stream.match_word("turn") {
            return Ok(ConditionAst::YourTurn);
        }
        stream.restore(cp);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    stream.restore(cp);

    // "you descended this turn", "you've committed a crime this turn", "you've faced a
    // dilemma this turn", "you have a full party" (rules 700.8c, 700.11, 700.13, 700.17)
    if let Some(cond) = parse_player_stat_condition(stream) {
        return Ok(cond);
    }
    // "this card is in your graveyard" (rule 113.6b) or
    // "this card is in any zone other than <zones>" (rule 113.6c)
    if (stream.match_exact_token(&crate::tokenize::Token::SelfRef)
        || (stream.match_word("this")
            && (stream.match_word("card") || stream.match_word("creature"))))
        && stream.match_word("is")
        && stream.match_word("in")
    {
        if stream.match_word("your") {
            let zone = if stream.match_word("graveyard") {
                Some(mtg_ir::zone::ZoneKind::Graveyard)
            } else if stream.match_word("hand") {
                Some(mtg_ir::zone::ZoneKind::Hand)
            } else {
                None
            };
            if let Some(zone) = zone {
                return Ok(ConditionAst::SourceInZone(zone));
            }
        } else if stream.match_word("any")
            && stream.match_word("zone")
            && stream.match_word("other")
            && stream.match_word("than")
        {
            let mut zones = Vec::new();
            while let Some(zone) = parse_condition_zone_name(stream) {
                if !zones.contains(&zone) {
                    zones.push(zone);
                }
                let cp_sep = stream.checkpoint();
                let had_comma = stream.match_exact_token(&Token::Comma);
                let had_conj = stream.match_word("or") || stream.match_word("and");
                if !had_comma && !had_conj {
                    stream.restore(cp_sep);
                    break;
                }
            }
            if !zones.is_empty() {
                return Ok(ConditionAst::SourceNotInZones(zones));
            }
        }
    }
    stream.restore(cp);

    // "it targets <noun phrase>"
    if stream.match_word("it") && stream.match_word("targets") {
        let np = parse_noun_phrase(stream)?;
        return Ok(ConditionAst::TargetsMatch(np));
    }
    stream.restore(cp);

    // "an opponent controls no <noun phrase>"
    if stream.match_word("an") && stream.match_word("opponent") && stream.match_word("controls") {
        if stream.match_word("no") {
            let mut filter = parse_noun_phrase(stream)?;
            filter.qualifiers.push(QualifierAst::AnOpponentControls);
            return Ok(ConditionAst::ControlCount {
                filter,
                cmp: mtg_ir::obj_ref::Cmp::Equal,
                count: ValueAst::Fixed(0),
            });
        }
        stream.restore(cp);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    stream.restore(cp);

    // "you control <noun phrase>" / "you control N or more <noun phrase>"
    if stream.match_word("you") && stream.match_word("control") {
        if stream.match_word("no") {
            let filter = parse_noun_phrase(stream)?;
            return Ok(ConditionAst::ControlCount {
                filter,
                cmp: mtg_ir::obj_ref::Cmp::Equal,
                count: ValueAst::Fixed(0),
            });
        }
        let cp_count = stream.checkpoint();
        if let Some(Token::Number(n)) = stream.peek_token().cloned() {
            stream.next();
            if stream.match_word("or") && stream.match_word("more") {
                let filter = parse_noun_phrase(stream)?;
                return Ok(ConditionAst::ControlCount {
                    filter,
                    cmp: mtg_ir::obj_ref::Cmp::GreaterOrEqual,
                    count: ValueAst::Fixed(n),
                });
            }
            stream.restore(cp_count);
        }
        let np = parse_noun_phrase(stream)?;
        return Ok(ConditionAst::YouControl(np));
    }
    stream.restore(cp);

    // "you have N or more life"
    if stream.match_word("you") && stream.match_word("have") {
        let value = crate::grammar::object_phrase::parse_value(stream)?;
        let cmp = if stream.match_word("or") {
            if stream.match_word("more") || stream.match_word("greater") {
                mtg_ir::obj_ref::Cmp::GreaterOrEqual
            } else if stream.match_word("less") || stream.match_word("fewer") {
                mtg_ir::obj_ref::Cmp::LessOrEqual
            } else {
                return Err(ParseError::Unparsed(stream.remaining_span()));
            }
        } else {
            mtg_ir::obj_ref::Cmp::Equal
        };
        if stream.match_word("life") {
            return Ok(ConditionAst::LifeTotal { cmp, value });
        }
        // "you have three or fewer cards in hand"
        if (stream.match_word("cards") || stream.match_word("card")) && stream.match_word("in") {
            let _ = stream.match_word("your");
            if stream.match_word("hand") {
                return Ok(ConditionAst::Compare {
                    lhs: ValueAst::CardsInHand,
                    cmp,
                    rhs: value,
                });
            }
        }
        stream.restore(cp);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    stream.restore(cp);

    // "you attacked this turn"
    if stream.match_word("you")
        && stream.match_word("attacked")
        && stream.match_word("this")
        && stream.match_word("turn")
    {
        return Ok(ConditionAst::AttackedThisTurn);
    }
    stream.restore(cp);

    // "it had to attack" / "~ had to attack"
    if (stream.match_word("it") || stream.match_exact_token(&Token::SelfRef))
        && stream.match_word("had")
        && stream.match_word("to")
        && stream.match_word("attack")
    {
        let _ = stream.match_word("this") && stream.match_word("combat");
        return Ok(ConditionAst::HadToAttack);
    }
    stream.restore(cp);

    // "all of those [conditions] happened/occurred this turn" (rule 603.1b)
    if stream.match_word("all") && stream.match_word("of") && stream.match_word("those") {
        let _ = stream.match_word("conditions");
        if (stream.match_word("happened") || stream.match_word("occurred"))
            && stream.match_word("this")
            && stream.match_word("turn")
        {
            return Ok(ConditionAst::AllTriggerConditionsThisTurn);
        }
    }
    stream.restore(cp);

    // "it was kicked" / "this spell was kicked" (rule 607.2i)
    if (stream.match_exact_token(&Token::SelfRef)
        || stream.match_word("it")
        || (stream.match_word("this")
            && (stream.match_word("spell") || stream.match_word("permanent"))))
        && stream.match_word("was")
        && stream.match_word("kicked")
    {
        return Ok(ConditionAst::WasKicked);
    }
    stream.restore(cp);

    // "you paid as it entered" (rule 607.2g)
    if stream.match_word("you")
        && stream.match_word("paid")
        && stream.match_word("as")
        && (stream.match_word("it")
            || stream.match_word("this")
            || stream.match_exact_token(&Token::SelfRef))
        && stream.match_word("entered")
    {
        return Ok(ConditionAst::PaidAsEntered);
    }
    stream.restore(cp);

    // "you chose <word>" (rule 607.2f)
    if stream.match_word("you")
        && stream.match_word("chose")
        && let Some(word) = stream.peek_word().map(str::to_string)
    {
        stream.next();
        return Ok(ConditionAst::ChoseWord(word));
    }
    stream.restore(cp);

    // "this is the first/second/third time this ability has resolved this turn" (rule 603.7h)
    if stream.match_word("this") && stream.match_word("is") && stream.match_word("the") {
        let nth = if stream.match_word("first") {
            Some(1)
        } else if stream.match_word("second") {
            Some(2)
        } else if stream.match_word("third") {
            Some(3)
        } else if stream.match_word("fourth") {
            Some(4)
        } else {
            None
        };
        if let Some(n) = nth
            && stream.match_word("time")
            && stream.match_word("this")
            && stream.match_word("ability")
            && stream.match_word("has")
            && stream.match_word("resolved")
            && stream.match_word("this")
            && stream.match_word("turn")
        {
            return Ok(ConditionAst::AbilityResolvedThisTurn(n));
        }
    }
    // "its toughness is 3 or less"
    if stream.peek_word() == Some("its") {
        let lhs_r = crate::grammar::object_phrase::parse_value_expression(stream);
        if let Ok(lhs) = lhs_r {
            if stream.match_word("is") {
                if let Ok(rhs) = crate::grammar::object_phrase::parse_value(stream) {
                    let cmp = if stream.match_word("or") {
                        if stream.match_word("more") || stream.match_word("greater") {
                            Some(mtg_ir::obj_ref::Cmp::GreaterOrEqual)
                        } else if stream.match_word("less") || stream.match_word("fewer") {
                            Some(mtg_ir::obj_ref::Cmp::LessOrEqual)
                        } else {
                            None
                        }
                    } else {
                        Some(mtg_ir::obj_ref::Cmp::Equal)
                    };
                    if let Some(cmp) = cmp {
                        return Ok(ConditionAst::Compare { lhs, cmp, rhs });
                    }
                }
            }
        }
    }
    stream.restore(cp);

    // "it has a shield counter on it"
    if stream.match_exact_token(&Token::SelfRef) || stream.match_word("it") {
        if (stream.match_word("has") || stream.match_word("have"))
            && (stream.match_word("a") || stream.match_word("an"))
        {
            if let Some(counter) = crate::grammar::object_phrase::parse_counter_kind(stream) {
                if stream.match_word("counter")
                    && stream.match_word("on")
                    && (stream.match_exact_token(&Token::SelfRef) || stream.match_word("it"))
                {
                    return Ok(ConditionAst::HasCounter { counter });
                }
            }
        }
    }
    stream.restore(cp);
    Err(ParseError::Unparsed(stream.remaining_span()))
}

/// The conditions that ask whether a player stat of rule 700 reached a number.
fn parse_player_stat_condition(stream: &mut TokenStream) -> Option<ConditionAst> {
    use mtg_ir::PlayerStat;
    use mtg_ir::obj_ref::Cmp;
    let cp = stream.checkpoint();
    let at_least_one = |stat| ConditionAst::Compare {
        lhs: ValueAst::PlayerStat(stat),
        cmp: Cmp::GreaterOrEqual,
        rhs: ValueAst::Fixed(1),
    };
    // "you have the initiative" (rule 727.1)
    if stream.match_word("you")
        && stream.match_word("have")
        && stream.match_word("the")
        && stream.match_word("initiative")
    {
        return Some(at_least_one(PlayerStat::Initiative));
    }
    stream.restore(cp);
    // "you're the monarch" (rule 726.1)
    if stream.match_word("you're") || (stream.match_word("you") && stream.match_word("are")) {
        if stream.match_word("the") && stream.match_word("monarch") {
            return Some(at_least_one(PlayerStat::Monarch));
        }
        stream.restore(cp);
        return None;
    }
    stream.restore(cp);
    if !stream.match_word("you've") {
        if !stream.match_word("you") {
            stream.restore(cp);
            return None;
        }
        let _ = stream.match_word("have");
    }
    let cond = if stream.match_word("descended") {
        stream.match_word("this").then_some(())?;
        stream.match_word("turn").then_some(())?;
        Some(at_least_one(PlayerStat::DescendedThisTurn))
    } else if stream.match_word("committed")
        && stream.match_word("a")
        && stream.match_word("crime")
        && stream.match_word("this")
        && stream.match_word("turn")
    {
        Some(at_least_one(PlayerStat::CrimesCommittedThisTurn))
    } else if stream.match_word("faced")
        && stream.match_word("a")
        && stream.match_word("dilemma")
        && stream.match_word("this")
        && stream.match_word("turn")
    {
        Some(at_least_one(PlayerStat::DilemmasFacedThisTurn))
    } else if stream.match_word("a") && stream.match_word("full") && stream.match_word("party") {
        Some(ConditionAst::Compare {
            lhs: ValueAst::PlayerStat(PlayerStat::PartySize),
            cmp: Cmp::GreaterOrEqual,
            rhs: ValueAst::Fixed(4),
        })
    } else {
        None
    };
    if cond.is_none() {
        stream.restore(cp);
    }
    cond
}

fn parse_condition_zone_name(stream: &mut TokenStream) -> Option<mtg_ir::zone::ZoneKind> {
    use mtg_ir::zone::ZoneKind;
    let cp = stream.checkpoint();
    let _ = stream.match_word("the") || stream.match_word("your") || stream.match_word("a");
    let zone = if stream.match_word("battlefield") {
        Some(ZoneKind::Battlefield)
    } else if stream.match_word("graveyard") {
        Some(ZoneKind::Graveyard)
    } else if stream.match_word("hand") {
        Some(ZoneKind::Hand)
    } else if stream.match_word("library") {
        Some(ZoneKind::Library)
    } else if stream.match_word("stack") {
        Some(ZoneKind::Stack)
    } else if stream.match_word("exile") {
        Some(ZoneKind::Exile)
    } else if stream.match_word("command") {
        let _ = stream.match_word("zone");
        Some(ZoneKind::Command)
    } else {
        None
    };
    if zone.is_none() {
        stream.restore(cp);
    }
    zone
}

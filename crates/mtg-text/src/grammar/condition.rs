use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::parse_noun_phrase;
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;
use mtg_ir::PlayerStat;
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::obj_ref::{Cmp, PlayerRef};
use mtg_ir::player_stat::MAX_SPEED;

pub fn parse_condition(stream: &mut TokenStream) -> Result<ConditionAst, ParseError> {
    if let Some(condition) = crate::grammar::crews::crewed_by(stream) {
        return Ok(condition);
    }
    let cp = stream.checkpoint();

    if stream.match_word("it's") || (stream.match_word("it") && stream.match_word("is")) {
        if stream.match_word("your") && stream.match_word("turn") {
            return Ok(ConditionAst::YourTurn);
        }
        if stream.match_word("renowned") {
            return Ok(ConditionAst::ItIsRenowned);
        }
        if stream.match_word("bargained") {
            return Ok(ConditionAst::WasCastFor(mtg_ir::KeywordId::Bargain));
        }
        stream.restore(cp);
        if let Some(condition) = crate::grammar::daybound::day_or_night(stream) {
            return Ok(condition);
        }
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    stream.restore(cp);

    if let Some(cond) = parse_player_stat_condition(stream) {
        return Ok(cond);
    }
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
                let cp_and = stream.checkpoint();
                if stream.match_word("and")
                    && let Ok(other) = parse_condition(stream)
                {
                    return Ok(ConditionAst::All(vec![
                        ConditionAst::SourceInZone(zone),
                        other,
                    ]));
                }
                stream.restore(cp_and);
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

    if stream.match_word("you") && stream.match_word("win") {
        return Ok(ConditionAst::WonClash);
    }
    stream.restore(cp);

    if let Some(choice) = stream.peek_word().map(str::to_string) {
        stream.next();
        if match_words(stream, &["gets", "more", "votes"]) {
            let or_tied = match_words(stream, &["or", "the", "vote", "is", "tied"]);
            return Ok(ConditionAst::WonVote { choice, or_tied });
        }
        stream.restore(cp);
    }

    if stream.match_exact_token(&Token::SelfRef)
        && match_words(stream, &["is", "paired", "with", "another", "creature"])
    {
        return Ok(ConditionAst::Paired);
    }
    stream.restore(cp);
    if stream.match_exact_token(&Token::SelfRef)
        && match_words(stream, &["is", "attached", "to", "a", "creature"])
    {
        return Ok(ConditionAst::Attached);
    }
    stream.restore(cp);

    if (stream.match_exact_token(&Token::SelfRef) || stream.match_word("it"))
        && stream.match_word("is")
        && stream.match_word("monstrous")
    {
        return Ok(ConditionAst::Monstrous);
    }
    stream.restore(cp);

    if stream.match_exact_token(&Token::SelfRef) && stream.match_word("is") {
        let designation = if match_words(stream, &["your", "ring-bearer"]) {
            Some(AdjectiveAst::RingBearer)
        } else {
            [
                ("suspected", AdjectiveAst::Suspected),
                ("renowned", AdjectiveAst::Renowned),
                ("saddled", AdjectiveAst::Saddled),
            ]
            .into_iter()
            .find_map(|(word, designation)| stream.match_word(word).then_some(designation))
        };
        if let Some(designation) = designation {
            let mut designated = NounPhraseAst::self_ref();
            designated.adjectives.push(designation);
            return Ok(ConditionAst::YouControl(designated));
        }
    }
    stream.restore(cp);

    if stream.match_word("it") && stream.match_word("targets") {
        let np = parse_noun_phrase(stream)?;
        return Ok(ConditionAst::TargetsMatch(np));
    }
    stream.restore(cp);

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

    if match_words(stream, &["you", "control", "your", "commander"]) {
        return Ok(ConditionAst::YouControl(NounPhraseAst {
            determiner: None,
            adjectives: Vec::new(),
            head: HeadNounAst::Commander,
            qualifiers: vec![QualifierAst::YouOwn],
        }));
    }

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

    if stream.match_word("you")
        && stream.match_word("attacked")
        && stream.match_word("this")
        && stream.match_word("turn")
    {
        return Ok(ConditionAst::AttackedThisTurn);
    }
    stream.restore(cp);

    if (stream.match_word("it") || stream.match_exact_token(&Token::SelfRef))
        && stream.match_word("had")
        && stream.match_word("to")
        && stream.match_word("attack")
    {
        let _ = stream.match_word("this") && stream.match_word("combat");
        return Ok(ConditionAst::HadToAttack);
    }
    stream.restore(cp);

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

    if (stream.match_exact_token(&Token::SelfRef)
        || stream.match_word("it")
        || (stream.match_word("this")
            && (stream.match_word("spell") || stream.match_word("permanent"))))
        && stream.match_word("was")
        && stream.match_word("kicked")
    {
        let with = crate::grammar::kicker::parse_kicked_with(stream);
        let times = u32::from(stream.match_word("twice")) + 1;
        return Ok(ConditionAst::WasKicked { with, times });
    }
    stream.restore(cp);

    if let Some(devoured) = crate::grammar::counted::parse_devoured_one(stream) {
        return Ok(devoured);
    }

    if crate::grammar::trigger::match_words(stream, &["the", "gift"]) {
        let promised = ConditionAst::WasCastFor(mtg_ir::KeywordId::Gift);
        if crate::grammar::trigger::match_words(stream, &["was", "promised"]) {
            return Ok(promised);
        }
        if crate::grammar::trigger::match_words(stream, &["wasn't", "promised"]) {
            return Ok(ConditionAst::Not(Box::new(promised)));
        }
    }
    stream.restore(cp);

    if let Some(keyword) = crate::grammar::kicker::parse_cost_paid(stream) {
        return Ok(ConditionAst::WasCastFor(keyword));
    }

    if (stream.match_word("a") || stream.match_word("an"))
        && parse_noun_phrase(stream).is_ok()
        && stream.match_word("was")
        && stream.match_word("beheld")
    {
        return Ok(ConditionAst::AdditionalCostPaid(Some(
            mtg_ir::KeywordAction::Behold,
        )));
    }
    stream.restore(cp);

    if match_words(stream, &["evidence", "was", "collected"]) {
        return Ok(ConditionAst::AdditionalCostPaid(Some(
            mtg_ir::KeywordAction::CollectEvidence,
        )));
    }

    if (stream.match_exact_token(&Token::SelfRef) && stream.match_word("'s")
        || match_words(stream, &["this", "spell's"]))
        && match_words(stream, &["additional", "cost", "was", "paid"])
    {
        return Ok(ConditionAst::AdditionalCostPaid(None));
    }
    stream.restore(cp);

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

    if match_words(stream, &["tribute", "wasn't", "paid"]) {
        return Ok(ConditionAst::Not(Box::new(ConditionAst::PaidAsEntered)));
    }

    if stream.match_word("you")
        && stream.match_word("chose")
        && let Some(word) = stream.peek_word().map(str::to_string)
    {
        stream.next();
        return Ok(ConditionAst::ChoseWord(word));
    }
    stream.restore(cp);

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

    let itself = stream.match_exact_token(&Token::SelfRef);
    if itself || stream.match_word("it") {
        if (stream.match_word("has") || stream.match_word("have"))
            && (stream.match_word("a") || stream.match_word("an"))
        {
            if let Some(counter) = crate::grammar::object_phrase::parse_counter_kind(stream) {
                if stream.match_word("counter")
                    && stream.match_word("on")
                    && (stream.match_exact_token(&Token::SelfRef) || stream.match_word("it"))
                {
                    let object = if itself {
                        HeadNounAst::SelfToken
                    } else {
                        HeadNounAst::It
                    };
                    return Ok(ConditionAst::HasCounter { object, counter });
                }
            }
        }
    }
    stream.restore(cp);
    Err(ParseError::Unparsed(stream.remaining_span()))
}

fn parse_life_lost(stream: &mut TokenStream) -> Option<ConditionAst> {
    let start = stream.checkpoint();
    let players = if match_words(stream, &["an", "opponent"]) {
        PlayerRef::Each(Filter::Controller(TargetController::Opponent))
    } else if match_words(stream, &["a", "player"]) {
        PlayerRef::Each(Filter::And(Vec::new()))
    } else if stream.match_word("you've") || match_words(stream, &["you", "have"]) {
        PlayerRef::You
    } else {
        return None;
    };
    if match_words(stream, &["lost", "life", "this", "turn"]) {
        return Some(ConditionAst::Compare {
            lhs: ValueAst::StatOf(PlayerStat::LifeLostThisTurn, players),
            cmp: Cmp::GreaterOrEqual,
            rhs: ValueAst::Fixed(1),
        });
    }
    stream.restore(start);
    None
}

fn parse_player_stat_condition(stream: &mut TokenStream) -> Option<ConditionAst> {
    if let Some(condition) = parse_life_lost(stream) {
        return Some(condition);
    }
    let cp = stream.checkpoint();
    let at_least_one = |stat| ConditionAst::Compare {
        lhs: ValueAst::PlayerStat(stat),
        cmp: Cmp::GreaterOrEqual,
        rhs: ValueAst::Fixed(1),
    };
    if stream.match_word("you")
        && stream.match_word("have")
        && stream.match_word("the")
        && stream.match_word("initiative")
    {
        return Some(at_least_one(PlayerStat::Initiative));
    }
    stream.restore(cp);
    if match_words(stream, &["a", "nonland", "permanent", "left"])
        && match_words(stream, &["the", "battlefield", "this", "turn"])
        && match_words(stream, &["or", "a", "spell", "was", "warped"])
        && match_words(stream, &["this", "turn"])
    {
        return Some(at_least_one(PlayerStat::NonlandLeftOrWarpedThisTurn));
    }
    stream.restore(cp);
    if match_words(stream, &["you", "have", "the", "city's", "blessing"]) {
        return Some(at_least_one(PlayerStat::CitysBlessing));
    }
    if match_words(stream, &["you", "have", "an", "enduring", "story"]) {
        return Some(at_least_one(PlayerStat::EnduringStory));
    }
    if match_words(stream, &["you", "have", "max", "speed"]) {
        return Some(ConditionAst::Compare {
            lhs: ValueAst::PlayerStat(PlayerStat::Speed),
            cmp: Cmp::GreaterOrEqual,
            rhs: ValueAst::Fixed(i64::from(MAX_SPEED)),
        });
    }
    if stream.match_word("you're") || (stream.match_word("you") && stream.match_word("are")) {
        if stream.match_word("the") && stream.match_word("monarch") {
            return Some(at_least_one(PlayerStat::Monarch));
        }
        stream.restore(cp);
        return None;
    }
    stream.restore(cp);
    if match_words(
        stream,
        &[
            "you",
            "haven't",
            "activated",
            "an",
            "exhaust",
            "ability",
            "this",
            "turn",
        ],
    ) {
        return Some(ConditionAst::Not(Box::new(at_least_one(
            PlayerStat::ExhaustAbilitiesActivatedThisTurn,
        ))));
    }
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
    } else if match_words(
        stream,
        &["activated", "an", "exhaust", "ability", "this", "turn"],
    ) {
        Some(at_least_one(PlayerStat::ExhaustAbilitiesActivatedThisTurn))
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

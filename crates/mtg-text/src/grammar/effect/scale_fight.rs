use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::{parse_counter_kind, parse_noun_phrase};
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

fn it_np() -> NounPhraseAst {
    NounPhraseAst {
        determiner: None,
        head: HeadNounAst::It,
        adjectives: Vec::new(),
        qualifiers: Vec::new(),
    }
}

fn match_self_possessive(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    if stream.match_exact_token(&Token::SelfRef) && stream.match_word("'s") {
        return true;
    }
    stream.restore(cp);
    false
}

fn match_possessive_owner(stream: &mut TokenStream) -> Option<NounPhraseAst> {
    let cp = stream.checkpoint();
    if stream.match_word("its") {
        return Some(it_np());
    }
    if match_self_possessive(stream) {
        return Some(NounPhraseAst::self_ref());
    }
    if let Ok(mut np) = parse_noun_phrase(stream) {
        if let HeadNounAst::Subtype(ref mut st) = np.head
            && let Some(base) = st
                .strip_suffix("'s")
                .or_else(|| st.strip_suffix("\u{2019}s"))
        {
            *st = base.to_string();
            return Some(np);
        }
        if stream.match_exact_token(&Token::Symbol('\'')) && stream.match_word("s") {
            return Some(np);
        }
    }
    stream.restore(cp);
    None
}

fn parse_possessive_word(stream: &mut TokenStream) -> Result<Option<NounPhraseAst>, ParseError> {
    let cp = stream.checkpoint();
    if stream.match_word("its") {
        return Ok(Some(it_np()));
    }
    if match_self_possessive(stream) {
        return Ok(Some(NounPhraseAst::self_ref()));
    }
    if stream.match_word("target") {
        let head = if stream.match_word("creature")
            || stream.match_word("creature's")
            || stream.match_word("creature\u{2019}s")
        {
            HeadNounAst::Creature
        } else if stream.match_word("permanent")
            || stream.match_word("permanent's")
            || stream.match_word("permanent\u{2019}s")
        {
            HeadNounAst::Permanent
        } else {
            stream.restore(cp);
            return Ok(None);
        };
        let mut qualifiers = Vec::new();
        let cp_c = stream.checkpoint();
        if stream.match_word("you") && stream.match_word("control") {
            qualifiers.push(QualifierAst::YouControl);
        } else {
            stream.restore(cp_c);
        }
        return Ok(Some(NounPhraseAst {
            determiner: Some(DeterminerAst::Target),
            head,
            adjectives: Vec::new(),
            qualifiers,
        }));
    }
    Ok(match_possessive_owner(stream))
}

fn parse_scale_duration(stream: &mut TokenStream) -> DurationAst {
    let cp = stream.checkpoint();
    if stream.match_word("until")
        && stream.match_word("end")
        && stream.match_word("of")
        && stream.match_word("turn")
    {
        return DurationAst::UntilEndOfTurn;
    }
    stream.restore(cp);
    DurationAst::Indefinite
}

pub(crate) fn parse_scale_verb(
    stream: &mut TokenStream,
    subject: &SubjectAst,
) -> Result<Option<VerbAst>, ParseError> {
    let cp = stream.checkpoint();
    let factor = if stream.match_word("double") || stream.match_word("doubles") {
        2
    } else if stream.match_word("triple") || stream.match_word("triples") {
        3
    } else {
        return Ok(None);
    };

    if factor == 2 {
        let cp_life = stream.checkpoint();
        let life_player = if stream.match_word("your") {
            Some(SubjectAst::You)
        } else if stream.match_word("target")
            && (stream.match_word("player's") || stream.match_word("player\u{2019}s"))
        {
            Some(SubjectAst::TargetPlayer(Box::new(NounPhraseAst {
                determiner: Some(DeterminerAst::Target),
                head: HeadNounAst::Player,
                adjectives: Vec::new(),
                qualifiers: Vec::new(),
            })))
        } else {
            None
        };
        if let Some(player) = life_player
            && stream.match_word("life")
            && stream.match_word("total")
        {
            return Ok(Some(VerbAst::DoubleLife { player }));
        }
        stream.restore(cp_life);

        let cp_the = stream.checkpoint();
        if stream.match_word("the") && stream.match_word("number") && stream.match_word("of") {
            if stream.match_word("each")
                && stream.match_word("kind")
                && stream.match_word("of")
                && (stream.match_word("counter") || stream.match_word("counters"))
                && stream.match_word("on")
            {
                let target = parse_noun_phrase(stream)?;
                return Ok(Some(VerbAst::DoubleCounters {
                    target,
                    counter: None,
                }));
            }
            if let Some(kind) = parse_counter_kind(stream)
                && (stream.match_word("counter") || stream.match_word("counters"))
                && stream.match_word("on")
            {
                let target = parse_noun_phrase(stream)?;
                return Ok(Some(VerbAst::DoubleCounters {
                    target,
                    counter: Some(kind),
                }));
            }
        }
        stream.restore(cp_the);

        let cp_mana = stream.checkpoint();
        if stream.match_word("the")
            && stream.match_word("amount")
            && stream.match_word("of")
            && stream.match_word("each")
            && stream.match_word("type")
            && stream.match_word("of")
        {
            let _ = stream.match_word("unspent");
            if stream.match_word("mana") {
                let player = if stream.match_word("you") && stream.match_word("have") {
                    SubjectAst::You
                } else {
                    subject.clone()
                };
                return Ok(Some(VerbAst::DoubleMana { player }));
            }
        }
        stream.restore(cp_mana);
    }

    if let Some(target) = parse_possessive_word(stream)? {
        let mut power = false;
        let mut toughness = false;
        if stream.match_word("power") {
            power = true;
            let cp_and = stream.checkpoint();
            if stream.match_word("and") && stream.match_word("toughness") {
                toughness = true;
            } else {
                stream.restore(cp_and);
            }
        } else if stream.match_word("toughness") {
            toughness = true;
        }
        if power || toughness {
            let duration = parse_scale_duration(stream);
            return Ok(Some(VerbAst::ScalePt {
                target,
                factor,
                power,
                toughness,
                duration,
            }));
        }
    }

    stream.restore(cp);
    Ok(None)
}

pub(crate) fn parse_fight_clause(stream: &mut TokenStream) -> Result<Option<VerbAst>, ParseError> {
    let cp = stream.checkpoint();
    let Ok(first) = parse_noun_phrase(stream) else {
        stream.restore(cp);
        return Ok(None);
    };
    if stream.match_word("fights") {
        if let Ok(second) = parse_noun_phrase(stream) {
            return Ok(Some(VerbAst::Fight { first, second }));
        }
        stream.restore(cp);
        return Ok(None);
    }
    if stream.match_word("fight") {
        if stream.match_word("each") && stream.match_word("other") {
            return Ok(Some(VerbAst::Fight {
                first,
                second: it_np(),
            }));
        }
        if let Ok(second) = parse_noun_phrase(stream) {
            return Ok(Some(VerbAst::Fight { first, second }));
        }
    }
    stream.restore(cp);
    Ok(None)
}

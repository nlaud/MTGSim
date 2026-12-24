use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::effect::clause::match_until_source_leaves;
use crate::grammar::effect::parse_sentence;
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value};
use crate::grammar::stream::TokenStream;
use crate::grammar::trigger::match_words;
use crate::tokenize::Token;

fn is_em_dash(tok: &Token) -> bool {
    matches!(tok, Token::Symbol('\u{2014}') | Token::Minus)
}

pub(crate) fn parse_modern_action_verb(
    stream: &mut TokenStream,
    subject: &SubjectAst,
) -> Result<Option<VerbAst>, ParseError> {
    if stream.match_word("incubate") {
        let count = parse_value(stream)?;
        return Ok(Some(VerbAst::Incubate {
            count,
            player: subject.clone(),
        }));
    }
    if stream.match_word("recruit") {
        return Ok(Some(VerbAst::Recruit {
            player: subject.clone(),
        }));
    }
    if stream.match_word("suspect") {
        let target = parse_noun_phrase(stream)?;
        return Ok(Some(VerbAst::Suspect { target }));
    }
    if stream.match_word("harness") {
        let target = parse_noun_phrase(stream)?;
        return Ok(Some(VerbAst::Harness { target }));
    }
    if match_words(stream, &["time", "travel"]) || match_words(stream, &["time", "travels"]) {
        return Ok(Some(VerbAst::TimeTravel {
            player: subject.clone(),
        }));
    }
    if stream.match_word("discover") {
        let value = parse_value(stream)?;
        return Ok(Some(VerbAst::Discover {
            player: subject.clone(),
            value,
        }));
    }
    if stream.match_word("blight") || stream.match_word("blights") {
        let count = parse_value(stream)?;
        return Ok(Some(VerbAst::Blight {
            player: subject.clone(),
            count,
        }));
    }
    if stream.match_word("airbend") {
        let target = parse_noun_phrase(stream)?;
        return Ok(Some(VerbAst::Airbend { target }));
    }
    if stream.match_word("earthbend") {
        let count = parse_value(stream)?;
        return Ok(Some(VerbAst::Earthbend { count }));
    }
    if stream.match_word("empower")
        && (stream.match_word("jace") || stream.match_exact_token(&Token::SelfRef))
    {
        let count = parse_value(stream)?;
        return Ok(Some(VerbAst::EmpowerJace {
            player: subject.clone(),
            count,
        }));
    }
    if stream.match_word("assimilate") {
        let target = parse_noun_phrase(stream)?;
        let graveyard = parse_graveyard_owner(stream);
        return Ok(Some(VerbAst::Assimilate { target, graveyard }));
    }
    if (stream.match_word("faces") || stream.match_word("face"))
        && match_words(stream, &["a", "villainous", "choice"])
    {
        if stream.peek_token().is_some_and(is_em_dash) {
            stream.next();
        }
        return parse_villainous_options(stream, subject).map(Some);
    }
    Ok(None)
}

pub(crate) fn parse_repeats(stream: &mut TokenStream, verb: &VerbAst) -> usize {
    if matches!(
        verb,
        VerbAst::Incubate { .. }
            | VerbAst::TimeTravel { .. }
            | VerbAst::Manifest {
                kind: mtg_ir::effect::ManifestKind::ManifestDread,
                ..
            }
    ) {
        if stream.match_word("twice") {
            return 2;
        }
        let cp = stream.checkpoint();
        if stream.match_word("three") || stream.match_exact_token(&Token::Number(3)) {
            if stream.match_word("times") {
                return 3;
            }
            stream.restore(cp);
        }
    }
    1
}

fn parse_no_longer_suspected(stream: &mut TokenStream) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    let target = if stream.match_word("it's") || stream.match_word("they're") {
        Some(NounPhraseAst {
            determiner: None,
            adjectives: Vec::new(),
            head: HeadNounAst::It,
            qualifiers: Vec::new(),
        })
    } else {
        parse_noun_phrase(stream)
            .ok()
            .filter(|_| stream.match_word("is") || stream.match_word("are"))
    };
    if let Some(target) = target
        && match_words(stream, &["no", "longer", "suspected"])
    {
        return Some(VerbAst::EndSuspected { target });
    }
    stream.restore(cp);
    None
}

fn parse_graveyard_owner(stream: &mut TokenStream) -> Option<GraveyardOwnerAst> {
    let cp = stream.checkpoint();
    if stream.match_word("from") || stream.match_word("in") {
        for (words, owner) in [
            (&["a", "graveyard"][..], GraveyardOwnerAst::Any),
            (&["your", "graveyard"][..], GraveyardOwnerAst::You),
            (
                &["an", "opponent's", "graveyard"][..],
                GraveyardOwnerAst::Opponent,
            ),
        ] {
            if match_words(stream, words) {
                return Some(owner);
            }
        }
    }
    stream.restore(cp);
    None
}

fn parse_option_text(text: &str) -> Option<Vec<VerbAst>> {
    let named = ["They ", "they ", "That opponent ", "that opponent "]
        .iter()
        .find_map(|start| text.strip_prefix(start))
        .map(|rest| format!("That player {rest}"));
    let text = named.as_deref().unwrap_or(text);
    let tokens = crate::tokenize::tokenize(text);
    let mut stream = TokenStream::new(&tokens, text);
    let sentence = parse_sentence(&mut stream).ok()?;
    let plain = sentence.for_each.is_none() && sentence.where_x.is_none();
    (plain && !stream.has_more()).then_some(sentence.verbs)
}

fn parse_villainous_options(
    stream: &mut TokenStream,
    subject: &SubjectAst,
) -> Result<VerbAst, ParseError> {
    let start = stream.checkpoint();
    let mut splits = Vec::new();
    while stream.has_more() && stream.peek_token() != Some(&Token::Period) {
        let is_or = stream
            .peek_at(1)
            .is_some_and(|t| matches!(&t.token, Token::Word(w) if w.eq_ignore_ascii_case("or")));
        if stream.peek_token() == Some(&Token::Comma) && is_or {
            splits.push(stream.checkpoint());
        }
        stream.next();
    }
    let end = stream.checkpoint();
    for split in splits {
        stream.restore(split);
        let first = stream.slice_from(start);
        stream.next();
        stream.next();
        let second_start = stream.checkpoint();
        stream.restore(end);
        let second = stream.slice_from(second_start);
        if let Some(effects_a) = parse_option_text(&first)
            && let Some(effects_b) = parse_option_text(&second)
        {
            let _ = stream.match_exact_token(&Token::Period);
            return Ok(VerbAst::VillainousChoice {
                player: subject.clone(),
                option_a: first,
                option_b: second,
                effects_a,
                effects_b,
            });
        }
    }
    stream.restore(start);
    Err(ParseError::Unparsed(stream.remaining_span()))
}

pub(crate) fn parse_modern_subject_verb(stream: &mut TokenStream) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if match_words(stream, &["the", "ring", "tempts", "you"]) {
        return Some(VerbAst::RingTempts {
            player: SubjectAst::You,
        });
    }
    if match_words(stream, &["all", "damage", "already", "dealt", "to"])
        || match_words(
            stream,
            &["all", "other", "damage", "already", "dealt", "to"],
        )
    {
        if let Ok(target) = parse_noun_phrase(stream)
            && match_words(stream, &["is", "healed"])
        {
            return Some(VerbAst::HealDamage { target });
        }
        stream.restore(cp);
    }
    if let Some(ended) = parse_no_longer_suspected(stream) {
        return Some(ended);
    }
    if let Ok(target) = parse_noun_phrase(stream) {
        if match_words(
            stream,
            &["becomes", "saddled", "until", "end", "of", "turn"],
        ) {
            return Some(VerbAst::BecomeSaddled { target });
        }
        if stream.match_word("connives") || stream.match_word("connive") {
            let cp_val = stream.checkpoint();
            let count = parse_value(stream).unwrap_or_else(|_| {
                stream.restore(cp_val);
                ValueAst::Fixed(1)
            });
            return Some(VerbAst::Connive { target, count });
        }
        let cp_blocked = stream.checkpoint();
        if (stream.match_word("becomes") || stream.match_word("become"))
            && stream.match_word("blocked")
        {
            return Some(VerbAst::BecomeBlocked { target });
        }
        stream.restore(cp_blocked);
        if (stream.match_word("phases") || stream.match_word("phase")) && stream.match_word("out") {
            let until = match_until_source_leaves(stream);
            return Some(VerbAst::PhaseOut { target, until });
        }
        if (stream.match_word("endures") || stream.match_word("endure"))
            && let Ok(count) = parse_value(stream)
        {
            return Some(VerbAst::Endure { target, count });
        }
    }
    stream.restore(cp);
    None
}

//! Parser for the effects that add or skip turns, phases and steps (rules 500.7 to 500.11).

use crate::ast::ReplacementKindAst;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;
use mtg_ir::effect::{TurnChange, TurnPart};

fn words(stream: &mut TokenStream, list: &[&str]) -> bool {
    list.iter().all(|w| {
        stream.match_word(w)
            || (matches!(*w, "one" | "an" | "a") && stream.match_exact_token(&Token::Number(1)))
    })
}

/// "draw step", "upkeep step", "end step", "combat phase", "main phase" and so on, after the
/// determiner. A bare "main phase" is the postcombat one.
fn parse_part(stream: &mut TokenStream) -> Option<TurnPart> {
    let cp = stream.checkpoint();
    let part = if stream.match_word("draw") {
        TurnPart::Draw
    } else if stream.match_word("upkeep") {
        TurnPart::Upkeep
    } else if stream.match_word("end") {
        TurnPart::EndStep
    } else if stream.match_word("combat") {
        TurnPart::Combat
    } else if stream.match_word("precombat") {
        TurnPart::PrecombatMain
    } else if stream.match_word("postcombat") || stream.match_word("main") {
        TurnPart::PostcombatMain
    } else {
        stream.restore(cp);
        return None;
    };
    if part == TurnPart::PrecombatMain || part == TurnPart::PostcombatMain {
        let _ = stream.match_word("main");
    }
    if ["step", "steps", "phase", "phases"]
        .iter()
        .any(|word| stream.match_word(word))
    {
        return Some(part);
    }
    stream.restore(cp);
    None
}

/// A static ability that skips a step or phase (rules 614.1b and 614.10).
pub(crate) fn parse_static_skip(stream: &mut TokenStream) -> Option<ReplacementKindAst> {
    let cp = stream.checkpoint();
    let parsed = (|| {
        let everyone = words(stream, &["players", "skip", "their"]);
        if !everyone {
            stream.restore(cp);
        }
        if everyone || words(stream, &["skip", "your"]) {
            let part = parse_part(stream)?;
            let _ = stream.match_exact_token(&Token::Period);
            return (!stream.has_more()).then_some(ReplacementKindAst::SkipPart {
                everyone,
                part,
                optional: false,
                then: Vec::new(),
            });
        }
        stream.restore(cp);
        // Only the draw step can be offered: it follows a step in which players get priority.
        if !words(
            stream,
            &["if", "you", "would", "begin", "your", "draw", "step"],
        ) {
            return None;
        }
        let _ = stream.match_exact_token(&Token::Comma);
        if !words(stream, &["you", "may", "skip", "that"]) {
            return None;
        }
        // "that step" or "that draw step".
        let _ = stream.match_word("draw");
        if !words(stream, &["step", "instead"]) {
            return None;
        }
        let _ = stream.match_exact_token(&Token::Period);
        if !words(stream, &["if", "you", "do"]) {
            return None;
        }
        let _ = stream.match_exact_token(&Token::Comma);
        let then = crate::grammar::effect::parse_sentences(stream).ok()?;
        Some(ReplacementKindAst::SkipPart {
            everyone: false,
            part: TurnPart::Draw,
            optional: true,
            then,
        })
    })();
    if parsed.is_none() {
        stream.restore(cp);
    }
    parsed
}

/// One clause of the forms above. The subject, when there is one, was read already.
pub(crate) fn parse_turn_structure(stream: &mut TokenStream) -> Option<TurnChange> {
    let cp = stream.checkpoint();
    let parsed = (|| {
        if words(
            stream,
            &["take", "an", "extra", "turn", "after", "this", "one"],
        ) {
            return Some(TurnChange::ExtraTurn);
        }
        if stream.match_word("skip") {
            if !(stream.match_word("your") && stream.match_word("next")) {
                return None;
            }
            if stream.match_word("turn") {
                return Some(TurnChange::SkipNextTurn);
            }
            return parse_part(stream).map(TurnChange::SkipNext);
        }
        // "After this main phase, there is an additional ..." and the same for a step.
        let after = stream.match_word("after") && stream.match_word("this");
        let mut after_phase = false;
        if after {
            let _ = stream.match_word("main") || stream.match_word("combat");
            if stream.match_word("phase") {
                after_phase = true;
            } else if !stream.match_word("step") {
                return None;
            }
            let _ = stream.match_exact_token(&Token::Comma);
        }
        if !words(stream, &["there", "is", "an", "additional"]) {
            return None;
        }
        let part = parse_part(stream)?;
        let change = if part == TurnPart::Combat {
            let with_main = words(
                stream,
                &["followed", "by", "an", "additional", "main", "phase"],
            );
            TurnChange::AdditionalCombat { with_main }
        } else if after_phase {
            TurnChange::AdditionalStepAfterPhase(part)
        } else {
            TurnChange::AdditionalStep(part)
        };
        Some(change)
    })();
    if parsed.is_none() {
        stream.restore(cp);
    }
    parsed
}

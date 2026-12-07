//! Verbs that change the state of the game itself: winning, losing and drawing the game
//! (rule 104), and getting counters that a player keeps (rule 122.1).

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::parse_value;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;
use mtg_ir::effect::GameResultKind;
use mtg_ir::obj_ref::CounterKind;

/// Parses "win the game", "lose the game", "the game is a draw" and "get N poison counters".
/// Returns `None` and leaves the stream alone when the clause is none of these.
pub fn parse_game_state_verb(
    stream: &mut TokenStream,
    subject: &SubjectAst,
) -> Result<Option<VerbAst>, ParseError> {
    let cp = stream.checkpoint();

    for (verbs, result) in [
        (["win", "wins"], GameResultKind::Win),
        (["lose", "loses"], GameResultKind::Lose),
    ] {
        if (stream.match_word(verbs[0]) || stream.match_word(verbs[1]))
            && stream.match_word("the")
            && stream.match_word("game")
        {
            return Ok(Some(VerbAst::GameResult {
                player: subject.clone(),
                result,
            }));
        }
        stream.restore(cp);
    }

    if stream.match_word("the")
        && stream.match_word("game")
        && stream.match_word("is")
        && stream.match_word("a")
        && stream.match_word("draw")
    {
        return Ok(Some(VerbAst::GameResult {
            player: SubjectAst::EachPlayer,
            result: GameResultKind::Draw,
        }));
    }
    stream.restore(cp);

    if stream.match_word("get") || stream.match_word("gets") {
        // `you get an emblem with "<ability>"` (rule 114.1)
        let cp_emblem = stream.checkpoint();
        if stream.match_word("an")
            && stream.match_word("emblem")
            && stream.match_word("with")
            && let Some(text) = stream.take_quoted()
        {
            let ability = crate::grammar::sentence::parse_embedded_ability(&text)?;
            return Ok(Some(VerbAst::CreateEmblem {
                player: subject.clone(),
                abilities: vec![ability],
            }));
        }
        stream.restore(cp_emblem);
        // "you get {E}{E}": one energy counter for each symbol.
        if let Some(Token::Word(w)) = stream.peek_token() {
            let symbols = w.to_lowercase();
            let (kind, symbol) = if symbols.starts_with("{tk}") {
                (CounterKind::Ticket, "{tk}")
            } else {
                (CounterKind::Energy, "{e}")
            };
            let count = symbols.matches(symbol).count();
            if count > 0 && symbols.replace(symbol, "").is_empty() {
                stream.next();
                return Ok(Some(VerbAst::GivePlayerCounters {
                    player: subject.clone(),
                    counter: kind,
                    count: ValueAst::Fixed(count as i64),
                }));
            }
        }
        if let Ok(count) = parse_value(stream) {
            for (word, counter) in [
                ("poison", CounterKind::Poison),
                ("energy", CounterKind::Energy),
                ("experience", CounterKind::Experience),
                ("ticket", CounterKind::Ticket),
                ("rad", CounterKind::Rad),
            ] {
                let cp_kind = stream.checkpoint();
                if stream.match_word(word)
                    && (stream.match_word("counter") || stream.match_word("counters"))
                {
                    return Ok(Some(VerbAst::GivePlayerCounters {
                        player: subject.clone(),
                        counter,
                        count,
                    }));
                }
                stream.restore(cp_kind);
            }
        }
    }
    stream.restore(cp);
    Ok(None)
}

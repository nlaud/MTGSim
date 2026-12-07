//! Parser for "only during combat before blockers are declared" and its kin (rule 506.8).

use crate::grammar::stream::TokenStream;
use mtg_ir::ability::{CombatPoint, CombatTiming};

/// The point after "before" or "after": "attackers are declared", "blockers are declared",
/// "the combat damage step", "the end of combat step" or "the combat phase".
fn parse_point(stream: &mut TokenStream) -> Option<CombatPoint> {
    let cp = stream.checkpoint();
    let _ = stream.match_word("the");
    let cp_words = stream.checkpoint();
    if stream.match_word("attackers") && stream.match_word("are") && stream.match_word("declared") {
        return Some(CombatPoint::AttackersDeclared);
    }
    stream.restore(cp_words);
    if stream.match_word("blockers") && stream.match_word("are") && stream.match_word("declared") {
        return Some(CombatPoint::BlockersDeclared);
    }
    stream.restore(cp);
    if stream.match_word("the") {
        if stream.match_word("combat") {
            if stream.match_word("damage") && stream.match_word("step") {
                return Some(CombatPoint::CombatDamage);
            }
            if stream.match_word("phase") {
                return Some(CombatPoint::CombatPhase);
            }
        } else if stream.match_word("end")
            && stream.match_word("of")
            && stream.match_word("combat")
            && stream.match_word("step")
        {
            return Some(CombatPoint::EndOfCombat);
        }
    }
    stream.restore(cp);
    if stream.match_word("combat") {
        return Some(CombatPoint::CombatPhase);
    }
    stream.restore(cp);
    None
}

/// Parses `[during combat] [before <point>] [after <point>]` after "only". Returns `None`
/// without consuming anything when the words do not make a combat timing.
pub fn parse_combat_timing(stream: &mut TokenStream) -> Option<CombatTiming> {
    let cp = stream.checkpoint();
    let only_during_combat = stream.match_word("during") && stream.match_word("combat");
    let mut before = None;
    let mut after = None;
    if stream.match_word("before") {
        before = parse_point(stream);
    } else if stream.match_word("after") {
        after = parse_point(stream);
    }
    if before.is_none() && after.is_none() && !only_during_combat {
        stream.restore(cp);
        return None;
    }
    Some(CombatTiming {
        only_during_combat,
        before,
        after,
    })
}

use mtg_ir::keyword::KeywordId;

/// Checks if an attacking creature can legally be declared as an attacker without haste.
pub fn can_attack(summoning_sick: bool, keywords: &[KeywordId]) -> bool {
    if keywords.contains(&KeywordId::Defender) {
        return false;
    }
    if summoning_sick && !keywords.contains(&KeywordId::Haste) {
        return false;
    }
    true
}

/// Checks if attacking causes the creature to tap (vigilance, rule 702.20b).
pub fn taps_on_attack(keywords: &[KeywordId]) -> bool {
    !keywords.contains(&KeywordId::Vigilance)
}

/// Checks if a blocker can legally block an attacker (flying, reach, rules 702.9c, 702.17b).
pub fn can_block(attacker_kws: &[KeywordId], blocker_kws: &[KeywordId]) -> bool {
    if attacker_kws.contains(&KeywordId::Flying) {
        blocker_kws.contains(&KeywordId::Flying) || blocker_kws.contains(&KeywordId::Reach)
    } else {
        true
    }
}

/// Minimum number of blockers required to block this creature (menace, rule 702.111b).
pub fn min_blockers(attacker_kws: &[KeywordId]) -> usize {
    if attacker_kws.contains(&KeywordId::Menace) {
        2
    } else {
        1
    }
}

/// Checks if a creature deals combat damage in the first strike damage step.
pub fn has_first_strike_damage(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::FirstStrike) || keywords.contains(&KeywordId::DoubleStrike)
}

/// Checks if a creature deals combat damage in the regular combat damage step.
pub fn has_regular_combat_damage(keywords: &[KeywordId]) -> bool {
    !keywords.contains(&KeywordId::FirstStrike) || keywords.contains(&KeywordId::DoubleStrike)
}

/// Checks if an object has hexproof against an opponent (rule 702.11).
pub fn is_hexproof_against(keywords: &[KeywordId], is_opponent: bool) -> bool {
    is_opponent && keywords.contains(&KeywordId::Hexproof)
}

/// Checks if a spell or ability controlled by a player cannot target an object with these
/// keywords: shroud stops every player (rule 702.18b), hexproof stops the opponents of the
/// object's controller (rule 702.11b).
pub fn is_untargetable_by(keywords: &[KeywordId], is_opponent: bool) -> bool {
    keywords.contains(&KeywordId::Shroud) || is_hexproof_against(keywords, is_opponent)
}

/// Checks if an object is indestructible (rule 702.12).
pub fn is_indestructible(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Indestructible)
}

/// Checks if a source has lifelink (rule 702.15).
pub fn has_lifelink(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Lifelink)
}

/// Checks if a source has deathtouch (rule 702.2).
pub fn has_deathtouch(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Deathtouch)
}

/// Checks if a source has trample (rule 702.19).
pub fn has_trample(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Trample)
}

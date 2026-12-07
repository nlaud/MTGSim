//! Deck construction rules of the Commander variant and of companions: who can be a commander,
//! which two cards may share the command zone, color identity, and companion conditions
//! (rules 702.124, 702.139, 903.3 to 903.5 and 903.12).

use crate::db::CardDetail;
use crate::decklist::DeckSection;
use crate::format::{CommanderDeckRules, DeckRules, FormatKey};
use crate::validate::ValidationProblem;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct EntryDetail {
    pub line_number: usize,
    pub section: DeckSection,
    pub quantity: u32,
    pub typed_name: String,
    pub card: Option<CardDetail>,
    /// Key shared by cards with interchangeable names (rule 201.3b).
    pub interchangeable_key: Option<String>,
    /// Colors circled for this card during deck construction, such as `"WB"` (rule 207.5).
    pub circled: Option<String>,
}

/// Effective color identity letters for an entry, including circled colors (rules 207.5, 903.4).
fn entry_color_identity(card: &CardDetail, circled: Option<&str>) -> Vec<String> {
    let mut colors = card_color_identity(card);
    if let Some(letters) = circled {
        for ch in letters.chars() {
            let upper = ch.to_ascii_uppercase();
            if matches!(upper, 'W' | 'U' | 'B' | 'R' | 'G') {
                let s = upper.to_string();
                if !colors.contains(&s) {
                    colors.push(s);
                }
            }
        }
    }
    colors
}

/// Whether a type line has a word, such as "Legendary" or "Creature", in any letter case.
fn has_type_word(type_line: &str, word: &str) -> bool {
    type_line
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w.eq_ignore_ascii_case(word))
}

/// Canonical order of WUBRG color codes.
const WUBRG: [&str; 5] = ["W", "U", "B", "R", "G"];

fn push_color_code(out: &mut Vec<String>, code: &str) {
    let upper = code.trim().to_ascii_uppercase();
    if WUBRG.contains(&upper.as_str()) && !out.contains(&upper) {
        out.push(upper);
    }
}

fn color_word_to_code(word: &str) -> Option<&'static str> {
    match word.trim().to_ascii_lowercase().as_str() {
        "white" | "w" => Some("W"),
        "blue" | "u" => Some("U"),
        "black" | "b" => Some("B"),
        "red" | "r" => Some("R"),
        "green" | "g" => Some("G"),
        _ => None,
    }
}

/// Extracts color codes (W/U/B/R/G) from mana symbols inside `{...}` braces in text.
/// Callers pass stripped text to ignore reminder text (rule 903.4c).
pub fn extract_mana_symbol_colors(text: &str) -> Vec<String> {
    let mut colors = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('}') else {
            break;
        };
        let inside = &after_open[..close];
        for part in inside.split('/') {
            match part.trim().to_ascii_uppercase().as_str() {
                "W" => push_color_code(&mut colors, "W"),
                "U" => push_color_code(&mut colors, "U"),
                "B" => push_color_code(&mut colors, "B"),
                "R" => push_color_code(&mut colors, "R"),
                "G" => push_color_code(&mut colors, "G"),
                _ => {}
            }
        }
        rest = &after_open[close + 1..];
    }
    colors
}

/// Extracts colors defined by a characteristic-defining ability like "<Name> is red and green"
/// or "is all colors" (rules 604.3 and 903.4).
fn extract_cda_colors(card_name: &str, oracle_text: &str) -> Vec<String> {
    let mut colors = Vec::new();
    let stripped = strip_reminder_text(oracle_text);
    let folded_name = card_name.to_ascii_lowercase();
    for raw_line in stripped.lines() {
        let cleaned = raw_line.trim().trim_end_matches('.').to_ascii_lowercase();
        if cleaned.is_empty() {
            continue;
        }
        let rest = if let Some(r) = cleaned.strip_prefix(&format!("{folded_name} is ")) {
            r
        } else if let Some(r) = cleaned.strip_prefix("this creature is ") {
            r
        } else if let Some(r) = cleaned.strip_prefix("this spell is ") {
            r
        } else if let Some(r) = cleaned.strip_prefix("this card is ") {
            r
        } else {
            continue;
        };
        if rest == "all colors" {
            for c in WUBRG {
                push_color_code(&mut colors, c);
            }
            continue;
        }
        let words: Vec<&str> = rest
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| !w.is_empty() && *w != "and")
            .collect();
        if !words.is_empty() && words.iter().all(|w| color_word_to_code(w).is_some()) {
            for w in words {
                if let Some(c) = color_word_to_code(w) {
                    push_color_code(&mut colors, c);
                }
            }
        }
    }
    colors
}

/// Computes a card's color identity according to rule 903.4, 903.4c, 903.4d, and 903.4e:
/// mana symbols in mana cost and non-reminder rules text across all faces/characteristics,
/// plus color indicators / `colors` and characteristic-defining abilities.
pub fn card_color_identity(card: &CardDetail) -> Vec<String> {
    let mut colors = Vec::new();
    for c in &card.color_identity {
        push_color_code(&mut colors, c);
    }
    for c in &card.colors {
        push_color_code(&mut colors, c);
    }

    let is_basic = has_type_word(&card.type_line, "basic");
    for c in extract_mana_symbol_colors(&card.mana_cost) {
        push_color_code(&mut colors, &c);
    }
    if !is_basic {
        for c in extract_mana_symbol_colors(&strip_reminder_text(&card.oracle_text)) {
            push_color_code(&mut colors, &c);
        }
    }
    for c in extract_cda_colors(&card.name, &card.oracle_text) {
        push_color_code(&mut colors, &c);
    }

    for face in &card.faces {
        for c in extract_mana_symbol_colors(&face.mana_cost) {
            push_color_code(&mut colors, &c);
        }
        for c in extract_mana_symbol_colors(&strip_reminder_text(&face.oracle_text)) {
            push_color_code(&mut colors, &c);
        }
        for c in extract_cda_colors(&face.name, &face.oracle_text) {
            push_color_code(&mut colors, &c);
        }
    }

    colors.sort_by_key(|c| WUBRG.iter().position(|w| *w == c.as_str()).unwrap_or(99));
    colors
}

/// Whether the card has a static ability causing a player to choose a color before the game begins
/// (rule 903.4b).
pub fn has_pregame_color_choice(card: &CardDetail) -> bool {
    let check = |text: &str| {
        let lower = strip_reminder_text(text).to_ascii_lowercase();
        (lower.contains("before the game begins") && lower.contains("choose a color"))
            || lower.contains("choose a color before the game begins")
    };
    check(&card.oracle_text) || card.faces.iter().any(|f| check(&f.oracle_text))
}

/// Deck construction exceptions granted ONLY while the card is designated as a deck's commander
/// (rule 903.5e).
#[derive(Debug, Default)]
struct CommanderDeckExceptions {
    /// Subtypes (lowercased) whose cards may have any color identity.
    any_color_identity_subtypes: HashSet<String>,
    /// Whether any basic land card may be included regardless of color identity.
    allow_any_basic_lands: bool,
}

fn extract_commander_exceptions(card: &CardDetail) -> CommanderDeckExceptions {
    let mut ex = CommanderDeckExceptions::default();
    let mut scan_text = |text: &str| {
        let stripped = strip_reminder_text(text);
        for raw_line in stripped.lines() {
            let lower = raw_line.trim().to_ascii_lowercase();
            let is_commander_scoped = lower.contains("is your commander")
                || lower.contains("with this commander")
                || lower.contains("commander's deck");
            if !is_commander_scoped {
                continue;
            }
            if lower.contains("any basic land cards") {
                ex.allow_any_basic_lands = true;
            }
            // Match "<subtype> cards of any color identity"
            if let Some(idx) = lower.find(" cards of any color identity") {
                let prefix = lower[..idx].trim();
                if let Some(subtype) = prefix.split_whitespace().last() {
                    let clean: String = subtype.chars().filter(|c| c.is_alphabetic()).collect();
                    if !clean.is_empty() {
                        ex.any_color_identity_subtypes.insert(clean);
                    }
                }
            }
        }
    };
    scan_text(&card.oracle_text);
    for face in &card.faces {
        scan_text(&face.oracle_text);
    }
    ex
}

pub fn is_eligible_commander(card: &CardDetail, allow_planeswalker: bool) -> bool {
    let lower = card.oracle_text.to_lowercase();
    if lower.contains("can be your commander") {
        return true;
    }
    for face in &card.faces {
        if face
            .oracle_text
            .to_lowercase()
            .contains("can be your commander")
        {
            return true;
        }
    }

    let type_line = if !card.faces.is_empty() {
        &card.faces[0].type_line
    } else {
        &card.type_line
    };
    let power = if !card.faces.is_empty() {
        card.faces[0].power.as_ref()
    } else {
        card.power.as_ref()
    };
    let toughness = if !card.faces.is_empty() {
        card.faces[0].toughness.as_ref()
    } else {
        card.toughness.as_ref()
    };

    let is_legendary = has_type_word(type_line, "legendary");
    if !is_legendary {
        return false;
    }

    let is_creature = has_type_word(type_line, "creature");
    if is_creature {
        return true;
    }

    let is_vehicle = has_type_word(type_line, "vehicle");
    let is_spacecraft = has_type_word(type_line, "spacecraft");
    if (is_vehicle || is_spacecraft) && power.is_some() && toughness.is_some() {
        return true;
    }

    if allow_planeswalker {
        let is_planeswalker = has_type_word(type_line, "planeswalker");
        if is_planeswalker {
            return true;
        }
    }

    false
}

pub fn get_basic_land_types(card: &CardDetail) -> Vec<(&'static str, &'static str)> {
    let mut res = Vec::new();
    let mut check_line = |line: &str| {
        for word in line.split(|c: char| !c.is_alphabetic()) {
            let pair = match word.to_ascii_lowercase().as_str() {
                "plains" => Some(("Plains", "W")),
                "island" => Some(("Island", "U")),
                "swamp" => Some(("Swamp", "B")),
                "mountain" => Some(("Mountain", "R")),
                "forest" => Some(("Forest", "G")),
                _ => None,
            };
            if let Some(p) = pair
                && !res.contains(&p)
            {
                res.push(p);
            }
        }
    };
    check_line(&card.type_line);
    for face in &card.faces {
        check_line(&face.type_line);
    }
    res
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartnerAbility {
    PlainPartner,
    PartnerWith(String),
    PartnerVariant(String),
    ChooseABackground,
    DoctorsCompanion,
}

pub fn strip_reminder_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_paren = false;
    for c in text.chars() {
        if c == '(' {
            in_paren = true;
        } else if c == ')' {
            in_paren = false;
            out.push(' ');
        } else if !in_paren {
            out.push(c);
        }
    }
    out
}

pub fn extract_partner_abilities(card: &CardDetail) -> Vec<PartnerAbility> {
    let mut abilities = Vec::new();
    let mut check_text = |text: &str| {
        let stripped = strip_reminder_text(text);
        for line in stripped.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let lower = trimmed
                .to_ascii_lowercase()
                .replace(['\u{2014}', '\u{2013}'], "-");
            let cleaned = lower.strip_suffix('.').unwrap_or(&lower).trim();

            if cleaned == "partner" {
                if !abilities.contains(&PartnerAbility::PlainPartner) {
                    abilities.push(PartnerAbility::PlainPartner);
                }
            } else if let Some(target) = cleaned.strip_prefix("partner with ") {
                let target_name = target.trim().to_string();
                if !abilities.iter().any(|a| {
                    matches!(a, PartnerAbility::PartnerWith(n) if n.eq_ignore_ascii_case(&target_name))
                }) {
                    abilities.push(PartnerAbility::PartnerWith(target_name));
                }
            } else if let Some(var) = cleaned.strip_prefix("partner -") {
                let var_name = var.trim().to_string();
                if !abilities.iter().any(|a| {
                    matches!(a, PartnerAbility::PartnerVariant(n) if n.eq_ignore_ascii_case(&var_name))
                }) {
                    abilities.push(PartnerAbility::PartnerVariant(var_name));
                }
            } else if cleaned == "friends forever" {
                if !abilities.iter().any(|a| {
                    matches!(a, PartnerAbility::PartnerVariant(n) if n.eq_ignore_ascii_case("friends forever"))
                }) {
                    abilities.push(PartnerAbility::PartnerVariant("friends forever".to_string()));
                }
            } else if cleaned == "character select" {
                if !abilities.iter().any(|a| {
                    matches!(a, PartnerAbility::PartnerVariant(n) if n.eq_ignore_ascii_case("character select"))
                }) {
                    abilities.push(PartnerAbility::PartnerVariant("character select".to_string()));
                }
            } else if cleaned == "choose a background" {
                if !abilities.contains(&PartnerAbility::ChooseABackground) {
                    abilities.push(PartnerAbility::ChooseABackground);
                }
            } else if cleaned == "doctor's companion"
                && !abilities.contains(&PartnerAbility::DoctorsCompanion)
            {
                abilities.push(PartnerAbility::DoctorsCompanion);
            }
        }
    };

    check_text(&card.oracle_text);
    for face in &card.faces {
        check_text(&face.oracle_text);
    }
    abilities
}

pub fn is_legendary_background_enchantment(card: &CardDetail) -> bool {
    let check = |type_line: &str| {
        let is_legendary = has_type_word(type_line, "legendary");
        let is_enchantment = has_type_word(type_line, "enchantment");
        let is_background = has_type_word(type_line, "background");
        is_legendary && is_enchantment && is_background
    };
    if check(&card.type_line) {
        return true;
    }
    card.faces.iter().any(|f| check(&f.type_line))
}

pub fn is_legendary_time_lord_doctor(card: &CardDetail) -> bool {
    let check = |type_line: &str| {
        let words: Vec<&str> = type_line
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| !w.is_empty())
            .collect();
        let is_legendary = words.iter().any(|w| w.eq_ignore_ascii_case("legendary"));
        let is_creature = words.iter().any(|w| w.eq_ignore_ascii_case("creature"));
        let has_doctor = words.iter().any(|w| w.eq_ignore_ascii_case("doctor"));
        let has_time = words.iter().any(|w| w.eq_ignore_ascii_case("time"));
        let has_lord = words.iter().any(|w| w.eq_ignore_ascii_case("lord"));
        is_legendary && is_creature && has_doctor && has_time && has_lord
    };
    let is_tl_doc = check(&card.type_line) || card.faces.iter().any(|f| check(&f.type_line));
    if !is_tl_doc {
        return false;
    }
    // Rule 702.124m: must not have Doctor's companion
    let abilities = extract_partner_abilities(card);
    !abilities.contains(&PartnerAbility::DoctorsCompanion)
}

pub fn validate_commander_pair(cmd_a: &CardDetail, cmd_b: &CardDetail) -> Result<(), String> {
    let a_abilities = extract_partner_abilities(cmd_a);
    let b_abilities = extract_partner_abilities(cmd_b);

    // Case 1: Plain Partner (rule 702.124a)
    if a_abilities.contains(&PartnerAbility::PlainPartner)
        && b_abilities.contains(&PartnerAbility::PlainPartner)
    {
        return Ok(());
    }

    // Case 2: Partner - [variant] (rule 702.124g)
    for a in &a_abilities {
        if let PartnerAbility::PartnerVariant(v1) = a {
            for b in &b_abilities {
                if let PartnerAbility::PartnerVariant(v2) = b
                    && v1.eq_ignore_ascii_case(v2)
                {
                    return Ok(());
                }
            }
        }
    }

    // Case 3: Partner with [name] (rule 702.124f)
    let a_names_b = a_abilities.iter().any(|a| {
        if let PartnerAbility::PartnerWith(name) = a {
            cmd_b.name.eq_ignore_ascii_case(name)
                || cmd_b.name.to_lowercase().contains(&name.to_lowercase())
        } else {
            false
        }
    });
    let b_names_a = b_abilities.iter().any(|b| {
        if let PartnerAbility::PartnerWith(name) = b {
            cmd_a.name.eq_ignore_ascii_case(name)
                || cmd_a.name.to_lowercase().contains(&name.to_lowercase())
        } else {
            false
        }
    });
    if a_names_b && b_names_a {
        return Ok(());
    }

    // Case 4: Choose a Background (rule 702.124h)
    let a_bg = a_abilities.contains(&PartnerAbility::ChooseABackground)
        && is_legendary_background_enchantment(cmd_b);
    let b_bg = b_abilities.contains(&PartnerAbility::ChooseABackground)
        && is_legendary_background_enchantment(cmd_a);
    if a_bg || b_bg {
        return Ok(());
    }

    // Case 5: Doctor's companion (rule 702.124m)
    let a_doc = a_abilities.contains(&PartnerAbility::DoctorsCompanion)
        && is_legendary_time_lord_doctor(cmd_b);
    let b_doc = b_abilities.contains(&PartnerAbility::DoctorsCompanion)
        && is_legendary_time_lord_doctor(cmd_a);
    if a_doc || b_doc {
        return Ok(());
    }

    // If none matched, report appropriate error
    if a_abilities.is_empty() && b_abilities.is_empty() {
        return Err(format!(
            "Neither {} nor {} has a partner ability (rule 702.124).",
            cmd_a.name, cmd_b.name
        ));
    }
    if a_abilities.is_empty() {
        return Err(format!(
            "{} has a partner ability but {} does not (rule 702.124).",
            cmd_b.name, cmd_a.name
        ));
    }
    if b_abilities.is_empty() {
        return Err(format!(
            "{} has a partner ability but {} does not (rule 702.124).",
            cmd_a.name, cmd_b.name
        ));
    }

    if a_abilities
        .iter()
        .any(|a| matches!(a, PartnerAbility::PartnerWith(_)))
        || b_abilities
            .iter()
            .any(|b| matches!(b, PartnerAbility::PartnerWith(_)))
    {
        return Err(format!(
            "{} and {} do not name each other with partner with (rule 702.124f).",
            cmd_a.name, cmd_b.name
        ));
    }

    if a_abilities.contains(&PartnerAbility::ChooseABackground)
        || b_abilities.contains(&PartnerAbility::ChooseABackground)
    {
        return Err(
            "Choose a Background requires the other commander to be a legendary Background enchantment (rule 702.124h)."
                .to_string(),
        );
    }

    if a_abilities.contains(&PartnerAbility::DoctorsCompanion)
        || b_abilities.contains(&PartnerAbility::DoctorsCompanion)
    {
        return Err(
            "Doctor's companion requires the other commander to be a legendary Time Lord Doctor creature (rule 702.124m)."
                .to_string(),
        );
    }

    Err(format!(
        "{} and {} have incompatible partner abilities (rule 702.124).",
        cmd_a.name, cmd_b.name
    ))
}

#[derive(Debug, Clone, PartialEq)]
pub enum CompanionCondition {
    SingletonNonland,
    EvenManaValues,
    OddManaValuesAndLands,
    MinManaValueAndLands(u32),
    MaxPermanentManaValue(u32),
    CreatureTypes(Vec<String>),
    SharedCardType,
    PermanentsHaveActivatedAbility,
    NoDuplicateManaSymbols,
    ExtraDeckSize(u32),
    Unknown(String),
}

pub fn parse_companion_condition(oracle_text: &str) -> Option<CompanionCondition> {
    let stripped = strip_reminder_text(oracle_text);
    for line in stripped.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed
            .to_ascii_lowercase()
            .replace(['\u{2014}', '\u{2013}'], "-");
        let Some(rest) = lower
            .strip_prefix("companion -")
            .or_else(|| lower.strip_prefix("companion-"))
        else {
            continue;
        };
        let cond = rest.trim().trim_end_matches('.').trim();

        if cond.contains("each nonland card in your starting deck has a different name") {
            return Some(CompanionCondition::SingletonNonland);
        }
        if cond.contains("contains only cards with even mana values") {
            return Some(CompanionCondition::EvenManaValues);
        }
        if cond.contains("contains only cards with odd mana values and land cards") {
            return Some(CompanionCondition::OddManaValuesAndLands);
        }
        if cond.contains("contains only cards with mana value")
            && cond.contains("or greater and land cards")
        {
            let n = cond
                .split_whitespace()
                .skip_while(|&w| w != "value")
                .nth(1)
                .and_then(|w| w.parse::<u32>().ok())
                .unwrap_or(3);
            return Some(CompanionCondition::MinManaValueAndLands(n));
        }
        if (cond.contains("each permanent card in your starting deck has mana value")
            || cond.contains("each permanent card in your starting deck has converted mana cost"))
            && cond.contains("or less")
        {
            let n = cond
                .split_whitespace()
                .skip_while(|&w| w != "value" && w != "cost")
                .nth(1)
                .and_then(|w| w.parse::<u32>().ok())
                .unwrap_or(2);
            return Some(CompanionCondition::MaxPermanentManaValue(n));
        }
        if cond.contains("each creature card in your starting deck is a")
            && cond.ends_with("card")
            && let Some(types_part) =
                cond.strip_prefix("each creature card in your starting deck is a ")
        {
            let types_str = types_part.strip_suffix(" card").unwrap_or(types_part);
            let types: Vec<String> = types_str
                .split(',')
                .flat_map(|part| part.split(" or "))
                .flat_map(|part| part.split(" and "))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            return Some(CompanionCondition::CreatureTypes(types));
        }
        if cond.contains("each nonland card in your starting deck shares a card type") {
            return Some(CompanionCondition::SharedCardType);
        }
        if cond.contains("each permanent card in your starting deck has an activated ability") {
            return Some(CompanionCondition::PermanentsHaveActivatedAbility);
        }
        if cond.contains(
            "no card in your starting deck has more than one of the same mana symbol in its mana cost",
        ) {
            return Some(CompanionCondition::NoDuplicateManaSymbols);
        }
        if cond.contains("contains at least")
            && cond.contains("cards more than the minimum deck size")
        {
            let mut n = 20u32;
            let words: Vec<&str> = cond.split_whitespace().collect();
            if let Some(pos) = words.iter().position(|&w| w == "least")
                && let Some(&num_word) = words.get(pos + 1)
            {
                if num_word == "twenty" {
                    n = 20;
                } else if let Ok(parsed_n) = num_word.parse::<u32>() {
                    n = parsed_n;
                }
            }
            return Some(CompanionCondition::ExtraDeckSize(n));
        }

        return Some(CompanionCondition::Unknown(trimmed.to_string()));
    }
    None
}

pub fn has_duplicate_mana_symbols(cost: &str) -> bool {
    let mut symbols: HashMap<&str, usize> = HashMap::new();
    let mut start = None;
    for (i, c) in cost.char_indices() {
        if c == '{' {
            start = Some(i);
        } else if c == '}'
            && let Some(s) = start
        {
            let sym = &cost[s..=i];
            let count = symbols.entry(sym).or_insert(0);
            *count += 1;
            if *count > 1 {
                return true;
            }
            start = None;
        }
    }
    false
}

pub fn has_activated_ability(card: &CardDetail) -> bool {
    let is_land = card
        .type_line
        .split_whitespace()
        .any(|w| w.eq_ignore_ascii_case("Land"));
    if is_land {
        return true;
    }
    let check_text = |text: &str| -> bool {
        let stripped = strip_reminder_text(text);
        for line in stripped.lines() {
            let trimmed = line.trim();
            if trimmed.contains(':') {
                return true;
            }
            let lower = trimmed.to_ascii_lowercase();
            if lower.starts_with("cycling ")
                || lower.starts_with("equip ")
                || lower.starts_with("crew ")
                || lower.starts_with("unearth ")
                || lower.starts_with("flashback ")
                || lower.starts_with("buyback ")
            {
                return true;
            }
        }
        false
    };
    if check_text(&card.oracle_text) {
        return true;
    }
    card.faces.iter().any(|f| check_text(&f.oracle_text))
}

pub fn check_companion_condition(
    condition: &CompanionCondition,
    starting_deck: &[&EntryDetail],
    deck_rules: &crate::format::DeckRules,
    deck_count: u32,
) -> Result<(), String> {
    match condition {
        CompanionCondition::SingletonNonland => {
            let mut seen_nonland = HashSet::new();
            for entry in starting_deck {
                if let Some(card) = &entry.card {
                    let is_land = card
                        .type_line
                        .split_whitespace()
                        .any(|w| w.eq_ignore_ascii_case("Land"));
                    if !is_land {
                        let key = entry
                            .interchangeable_key
                            .clone()
                            .unwrap_or_else(|| card.name.to_lowercase());
                        if entry.quantity > 1 || seen_nonland.contains(&key) {
                            return Err(format!("nonland card {} has multiple copies", card.name));
                        }
                        seen_nonland.insert(key);
                    }
                }
            }
            Ok(())
        }
        CompanionCondition::EvenManaValues => {
            for entry in starting_deck {
                if let Some(card) = &entry.card {
                    let mv = card.cmc.round() as i64;
                    if mv % 2 != 0 {
                        return Err(format!("{} has odd mana value {}", card.name, card.cmc));
                    }
                }
            }
            Ok(())
        }
        CompanionCondition::OddManaValuesAndLands => {
            for entry in starting_deck {
                if let Some(card) = &entry.card {
                    let is_land = card
                        .type_line
                        .split_whitespace()
                        .any(|w| w.eq_ignore_ascii_case("Land"));
                    if !is_land {
                        let mv = card.cmc.round() as i64;
                        if mv % 2 == 0 {
                            return Err(format!(
                                "nonland card {} has even mana value {}",
                                card.name, card.cmc
                            ));
                        }
                    }
                }
            }
            Ok(())
        }
        CompanionCondition::MinManaValueAndLands(min) => {
            for entry in starting_deck {
                if let Some(card) = &entry.card {
                    let is_land = card
                        .type_line
                        .split_whitespace()
                        .any(|w| w.eq_ignore_ascii_case("Land"));
                    if !is_land {
                        let mv = card.cmc.round() as u32;
                        if mv < *min {
                            return Err(format!(
                                "nonland card {} has mana value {} which is less than {}",
                                card.name, card.cmc, min
                            ));
                        }
                    }
                }
            }
            Ok(())
        }
        CompanionCondition::MaxPermanentManaValue(max) => {
            for entry in starting_deck {
                if let Some(card) = &entry.card {
                    let is_instant_or_sorcery = card.type_line.split_whitespace().any(|w| {
                        w.eq_ignore_ascii_case("Instant") || w.eq_ignore_ascii_case("Sorcery")
                    });
                    if !is_instant_or_sorcery {
                        let mv = card.cmc.round() as u32;
                        if mv > *max {
                            return Err(format!(
                                "permanent card {} has mana value {} which is greater than {}",
                                card.name, card.cmc, max
                            ));
                        }
                    }
                }
            }
            Ok(())
        }
        CompanionCondition::CreatureTypes(allowed_types) => {
            for entry in starting_deck {
                if let Some(card) = &entry.card {
                    let is_creature = card
                        .type_line
                        .split_whitespace()
                        .any(|w| w.eq_ignore_ascii_case("Creature"));
                    if is_creature {
                        let has_changeling = card.oracle_text.to_lowercase().contains("changeling")
                            || card
                                .keywords
                                .iter()
                                .any(|k| k.eq_ignore_ascii_case("changeling"));
                        if !has_changeling {
                            let type_lower = card.type_line.to_lowercase();
                            let matches_any = allowed_types.iter().any(|at| {
                                type_lower
                                    .split(|c: char| !c.is_alphabetic())
                                    .any(|w| w == at.to_lowercase())
                            });
                            if !matches_any {
                                return Err(format!(
                                    "creature card {} does not have any of the allowed creature types ({:?})",
                                    card.name, allowed_types
                                ));
                            }
                        }
                    }
                }
            }
            Ok(())
        }
        CompanionCondition::SharedCardType => {
            const MAIN_TYPES: &[&str] = &[
                "Artifact",
                "Battle",
                "Creature",
                "Enchantment",
                "Instant",
                "Planeswalker",
                "Sorcery",
            ];
            let mut common_types: Option<HashSet<&'static str>> = None;
            for entry in starting_deck {
                if let Some(card) = &entry.card {
                    let is_land = card
                        .type_line
                        .split_whitespace()
                        .any(|w| w.eq_ignore_ascii_case("Land"));
                    if !is_land {
                        let mut types_on_card = HashSet::new();
                        for &t in MAIN_TYPES {
                            if card
                                .type_line
                                .split_whitespace()
                                .any(|w| w.eq_ignore_ascii_case(t))
                            {
                                types_on_card.insert(t);
                            }
                        }
                        if let Some(common) = common_types.as_mut() {
                            common.retain(|t| types_on_card.contains(t));
                        } else {
                            common_types = Some(types_on_card);
                        }
                    }
                }
            }
            if let Some(common) = common_types
                && common.is_empty()
            {
                return Err("nonland cards do not share a card type".to_string());
            }
            Ok(())
        }
        CompanionCondition::PermanentsHaveActivatedAbility => {
            for entry in starting_deck {
                if let Some(card) = &entry.card {
                    let is_instant_or_sorcery = card.type_line.split_whitespace().any(|w| {
                        w.eq_ignore_ascii_case("Instant") || w.eq_ignore_ascii_case("Sorcery")
                    });
                    if !is_instant_or_sorcery && !has_activated_ability(card) {
                        return Err(format!(
                            "permanent card {} does not have an activated ability",
                            card.name
                        ));
                    }
                }
            }
            Ok(())
        }
        CompanionCondition::NoDuplicateManaSymbols => {
            for entry in starting_deck {
                if let Some(card) = &entry.card {
                    if has_duplicate_mana_symbols(&card.mana_cost) {
                        return Err(format!(
                            "card {} has duplicate mana symbols in its cost {}",
                            card.name, card.mana_cost
                        ));
                    }
                    for face in &card.faces {
                        if has_duplicate_mana_symbols(&face.mana_cost) {
                            return Err(format!(
                                "card face {} has duplicate mana symbols in its cost {}",
                                face.name, face.mana_cost
                            ));
                        }
                    }
                }
            }
            Ok(())
        }
        CompanionCondition::ExtraDeckSize(extra) => {
            let required = deck_rules.min_size + extra;
            if deck_count < required {
                return Err(format!(
                    "deck has {} cards, but requires at least {}",
                    deck_count, required
                ));
            }
            Ok(())
        }
        CompanionCondition::Unknown(_) => Ok(()),
    }
}

/// A problem with one line of the decklist.
fn line_problem(line_number: usize, message: String) -> ValidationProblem {
    ValidationProblem {
        target: format!("Line {line_number}"),
        line_number: Some(line_number),
        message,
        is_unknown: false,
        unknown_name: None,
        candidates: None,
    }
}

/// A problem with a whole section of the deck, such as its commanders.
fn section_problem(target: &str, message: String) -> ValidationProblem {
    ValidationProblem {
        target: target.to_string(),
        line_number: None,
        message,
        is_unknown: false,
        unknown_name: None,
        candidates: None,
    }
}

/// Checks the commanders of a deck and the cards their color identity allows
/// (rules 903.3 to 903.5, and 903.12 for Brawl).
pub(crate) fn check_commander_rules(
    format: FormatKey,
    cmd_rules: &CommanderDeckRules,
    entry_details: &[EntryDetail],
    commander_count: u32,
    commander_chosen_colors: &[&str],
    problems: &mut Vec<ValidationProblem>,
    illegal_lines: &mut HashSet<usize>,
) {
    let commander_entries: Vec<&EntryDetail> = entry_details
        .iter()
        .filter(|e| e.section == DeckSection::Commander)
        .collect();

    if commander_count == 0 {
        let rule_no = if format == FormatKey::Brawl {
            "rule 903.12c"
        } else {
            "rule 903.3"
        };
        problems.push(section_problem("Commander", format!(
                "{} decks must have a commander: add a Commander section with it to the decklist ({}).",
                format.display_name(),
                rule_no
            )));
    } else if commander_count > 2 {
        problems.push(section_problem(
            "Commander",
            format!(
                "{} decks cannot have more than two commanders (rule 903.3).",
                format.display_name()
            ),
        ));
    }

    // Two-commander pair validation (rules 702.124f to 702.124m)
    let is_valid_bg_pair = if commander_count == 2 && commander_entries.len() == 2 {
        if let (Some(card_a), Some(card_b)) =
            (&commander_entries[0].card, &commander_entries[1].card)
        {
            match validate_commander_pair(card_a, card_b) {
                Ok(()) => {
                    is_legendary_background_enchantment(card_a)
                        || is_legendary_background_enchantment(card_b)
                }
                Err(err_msg) => {
                    problems.push(section_problem("Commander", err_msg));
                    for cmd_entry in &commander_entries {
                        illegal_lines.insert(cmd_entry.line_number);
                    }
                    false
                }
            }
        } else {
            false
        }
    } else {
        false
    };

    for cmd_entry in &commander_entries {
        if cmd_entry.quantity > 1 {
            problems.push(line_problem(cmd_entry.line_number, format!(
                    "Line {}: {} has quantity {}. Commander decks allow only one copy of each commander (rule 903.5b).",
                    cmd_entry.line_number, cmd_entry.typed_name, cmd_entry.quantity
                )));
            illegal_lines.insert(cmd_entry.line_number);
        }

        if let Some(card) = &cmd_entry.card {
            let eligible = is_eligible_commander(card, cmd_rules.allow_planeswalker_commander)
                || (is_valid_bg_pair && is_legendary_background_enchantment(card));
            if !eligible {
                let rule_no = if format == FormatKey::Brawl {
                    "rule 903.12c"
                } else {
                    "rule 903.3"
                };
                problems.push(line_problem(
                    cmd_entry.line_number,
                    format!(
                        "Line {}: {} is not eligible to be a commander ({}).",
                        cmd_entry.line_number, card.name, rule_no
                    ),
                ));
                illegal_lines.insert(cmd_entry.line_number);
            }
        }
    }

    // Color identity and basic land type checks
    if commander_count > 0 {
        let mut combined_identity = HashSet::new();
        let mut exceptions = CommanderDeckExceptions::default();
        let mut any_choice_commander = false;
        for cmd_entry in &commander_entries {
            if let Some(card) = &cmd_entry.card {
                for c in entry_color_identity(card, cmd_entry.circled.as_deref()) {
                    combined_identity.insert(c);
                }
                if has_pregame_color_choice(card) {
                    any_choice_commander = true;
                }
                let card_ex = extract_commander_exceptions(card);
                exceptions
                    .any_color_identity_subtypes
                    .extend(card_ex.any_color_identity_subtypes);
                if card_ex.allow_any_basic_lands {
                    exceptions.allow_any_basic_lands = true;
                }
            }
        }
        if any_choice_commander {
            for col in commander_chosen_colors {
                if let Some(code) = color_word_to_code(col) {
                    combined_identity.insert(code.to_string());
                }
            }
        }

        let mut all_basic_land_types: HashSet<&'static str> = HashSet::new();
        if cmd_rules.colorless_commander_basics && combined_identity.is_empty() {
            for entry in entry_details {
                if entry.section == DeckSection::Deck
                    && let Some(card) = &entry.card
                {
                    let is_basic = has_type_word(&card.type_line, "basic");
                    if is_basic {
                        for (blt, _) in get_basic_land_types(card) {
                            all_basic_land_types.insert(blt);
                        }
                    }
                }
            }
        }

        for entry in entry_details {
            if entry.section == DeckSection::Commander {
                continue;
            }
            if let Some(card) = &entry.card {
                let is_basic = has_type_word(&card.type_line, "basic");
                let subtype_exempt = exceptions.any_color_identity_subtypes.iter().any(|sub| {
                    has_type_word(&card.type_line, sub)
                        || card.faces.iter().any(|f| has_type_word(&f.type_line, sub))
                });
                let basic_exempt = (exceptions.allow_any_basic_lands && is_basic)
                    || (cmd_rules.colorless_commander_basics
                        && combined_identity.is_empty()
                        && is_basic
                        && all_basic_land_types.len() <= 1);
                let mut already_flagged = false;
                let basic_types = get_basic_land_types(card);
                for (blt, color) in &basic_types {
                    if !combined_identity.contains(*color) && !subtype_exempt && !basic_exempt {
                        if cmd_rules.colorless_commander_basics
                            && combined_identity.is_empty()
                            && is_basic
                        {
                            if all_basic_land_types.len() > 1 {
                                problems.push(line_problem(entry.line_number, format!(
                                        "Line {}: {} has basic land type {} but Brawl decks with a colorless commander may only contain basic lands of one type (rule 903.12e).",
                                        entry.line_number, card.name, blt
                                    )));
                                illegal_lines.insert(entry.line_number);
                                already_flagged = true;
                            }
                        } else {
                            problems.push(line_problem(entry.line_number, format!(
                                    "Line {}: {} has basic land type {} that produces {} outside the commander's color identity (rule 903.5d).",
                                    entry.line_number, card.name, blt, color
                                )));
                            illegal_lines.insert(entry.line_number);
                            already_flagged = true;
                        }
                    }
                }

                if !already_flagged && !subtype_exempt && !basic_exempt {
                    let identity = entry_color_identity(card, entry.circled.as_deref());
                    for c in &identity {
                        if !combined_identity.contains(c) {
                            problems.push(line_problem(entry.line_number, format!(
                                    "Line {}: {} has color identity [{}] outside the commander's color identity (rule 903.5c).",
                                    entry.line_number,
                                    card.name,
                                    identity.join(", ")
                                )));
                            illegal_lines.insert(entry.line_number);
                            break;
                        }
                    }
                }
            }
        }
    }
}

/// Checks the companion of a deck: one card, with a companion ability whose condition the
/// starting deck meets (rule 702.139).
pub(crate) fn check_companion_rules(
    deck_rules: &DeckRules,
    entry_details: &[EntryDetail],
    deck_count: u32,
    problems: &mut Vec<ValidationProblem>,
    illegal_lines: &mut HashSet<usize>,
) {
    let companion_entries: Vec<&EntryDetail> = entry_details
        .iter()
        .filter(|e| e.section == DeckSection::Companion)
        .collect();
    let companion_count: u32 = companion_entries.iter().map(|e| e.quantity).sum();

    if companion_count > 1 {
        problems.push(section_problem(
            "Companion",
            "Only one companion is allowed (rule 702.139a).".to_string(),
        ));
        for comp_entry in &companion_entries {
            illegal_lines.insert(comp_entry.line_number);
        }
    }

    for comp_entry in &companion_entries {
        if comp_entry.quantity > 1 {
            problems.push(line_problem(
                comp_entry.line_number,
                format!(
                    "Line {}: Companion section allows only one copy (rule 702.139a).",
                    comp_entry.line_number
                ),
            ));
            illegal_lines.insert(comp_entry.line_number);
        }

        if let Some(card) = &comp_entry.card {
            if deck_rules.commander.is_some()
                && entry_details.iter().any(|e| {
                    matches!(e.section, DeckSection::Deck | DeckSection::Commander)
                        && e.card
                            .as_ref()
                            .is_some_and(|other| other.name.eq_ignore_ascii_case(&card.name))
                })
            {
                problems.push(line_problem(
                    comp_entry.line_number,
                    format!(
                        "Line {}: {} has the same name as a card in the starting deck or command zone (rule 903.11a).",
                        comp_entry.line_number, card.name
                    ),
                ));
                illegal_lines.insert(comp_entry.line_number);
            }

            let cond_opt = parse_companion_condition(&card.oracle_text).or_else(|| {
                card.faces
                    .iter()
                    .find_map(|f| parse_companion_condition(&f.oracle_text))
            });

            match cond_opt {
                None => {
                    problems.push(line_problem(
                        comp_entry.line_number,
                        format!(
                            "Line {}: {} does not have the companion ability (rule 702.139).",
                            comp_entry.line_number, card.name
                        ),
                    ));
                    illegal_lines.insert(comp_entry.line_number);
                }
                Some(CompanionCondition::Unknown(shape)) => {
                    problems.push(line_problem(
                        comp_entry.line_number,
                        format!(
                            "Warning: companion condition not checked: '{}' (rule 702.139).",
                            shape
                        ),
                    ));
                }
                Some(ref cond) => {
                    let starting_deck: Vec<&EntryDetail> = entry_details
                        .iter()
                        .filter(|e| {
                            e.section == DeckSection::Deck
                                || (deck_rules.commander.is_some()
                                    && e.section == DeckSection::Commander)
                        })
                        .collect();

                    if let Err(err_msg) =
                        check_companion_condition(cond, &starting_deck, deck_rules, deck_count)
                    {
                        problems.push(line_problem(
                            comp_entry.line_number,
                            format!(
                                "Line {}: {} fails companion condition: {} (rule 702.139).",
                                comp_entry.line_number, card.name, err_msg
                            ),
                        ));
                        illegal_lines.insert(comp_entry.line_number);
                    }
                }
            }
        }
    }
}

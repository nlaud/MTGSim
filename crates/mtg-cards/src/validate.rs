//! Deck validation against format rules and card database.

use crate::db::{CardDatabase, CardDetail};
use crate::decklist::{DeckSection, ParsedDecklist};
use crate::format::{FormatKey, card_copy_limit};
use crate::names::fold_name;
use crate::support::{SupportStatus, evaluate_support_status};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ValidationProblem {
    pub target: String,
    pub line_number: Option<usize>,
    pub message: String,
    pub is_unknown: bool,
    pub unknown_name: Option<String>,
    pub candidates: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ValidationTotals {
    pub deck_count: u32,
    pub sideboard_count: u32,
    pub commander_count: u32,
    pub unknown_count: u32,
    pub illegal_count: u32,
    pub not_implemented_distinct: u32,
    pub total_distinct_cards: u32,
    pub problems_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ResolvedDeckEntry {
    pub line_number: usize,
    pub section: DeckSection,
    pub quantity: u32,
    pub typed_name: String,
    pub resolved_name: Option<String>,
    pub oracle_id: Option<String>,
    pub printing_id: Option<String>,
    pub face_count: u32,
    pub flags: Vec<String>,
    pub support_status: SupportStatus,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ValidationReport {
    pub format: FormatKey,
    pub entries: Vec<ResolvedDeckEntry>,
    pub problems: Vec<ValidationProblem>,
    pub totals: ValidationTotals,
}

#[derive(Debug, Clone)]
pub struct EntryDetail {
    pub line_number: usize,
    pub section: DeckSection,
    pub quantity: u32,
    pub typed_name: String,
    pub card: Option<CardDetail>,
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

    let is_legendary = type_line
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w.eq_ignore_ascii_case("legendary"));
    if !is_legendary {
        return false;
    }

    let is_creature = type_line
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w.eq_ignore_ascii_case("creature"));
    if is_creature {
        return true;
    }

    let is_vehicle = type_line
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w.eq_ignore_ascii_case("vehicle"));
    let is_spacecraft = type_line
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w.eq_ignore_ascii_case("spacecraft"));
    if (is_vehicle || is_spacecraft) && power.is_some() && toughness.is_some() {
        return true;
    }

    if allow_planeswalker {
        let is_planeswalker = type_line
            .split(|c: char| !c.is_alphabetic())
            .any(|w| w.eq_ignore_ascii_case("planeswalker"));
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
        let is_legendary = type_line
            .split(|c: char| !c.is_alphabetic())
            .any(|w| w.eq_ignore_ascii_case("legendary"));
        let is_enchantment = type_line
            .split(|c: char| !c.is_alphabetic())
            .any(|w| w.eq_ignore_ascii_case("enchantment"));
        let is_background = type_line
            .split(|c: char| !c.is_alphabetic())
            .any(|w| w.eq_ignore_ascii_case("background"));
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
                        if entry.quantity > 1 || seen_nonland.contains(&card.name.to_lowercase()) {
                            return Err(format!("nonland card {} has multiple copies", card.name));
                        }
                        seen_nonland.insert(card.name.to_lowercase());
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

pub fn validate_deck(
    parsed: &ParsedDecklist,
    format: FormatKey,
    db: Option<&CardDatabase>,
) -> ValidationReport {
    let format_preset = format.format(2);
    let deck_rules = &format_preset.deck;
    let mut resolved_entries = Vec::new();
    let mut problems = Vec::new();

    // 1. Line errors from parser
    for err in &parsed.errors {
        problems.push(ValidationProblem {
            target: format!("Line {}", err.line_number),
            line_number: Some(err.line_number),
            message: err.message.clone(),
            is_unknown: false,
            unknown_name: None,
            candidates: None,
        });
    }

    let mut deck_count = 0u32;
    let mut sideboard_count = 0u32;
    let mut commander_count = 0u32;

    // Track card totals across deck + sideboard by key (oracle_id or folded name)
    // Key -> (total_qty, first_line_number, card_name, type_line, oracle_text, is_restricted)
    struct CardStats {
        total_qty: u32,
        first_line: usize,
        name: String,
        type_line: String,
        oracle_text: String,
        is_restricted: bool,
    }

    let mut card_stats: HashMap<String, CardStats> = HashMap::new();
    let mut distinct_oracle_ids = HashSet::new();
    let mut distinct_unknown_names = HashSet::new();
    let mut entry_details: Vec<EntryDetail> = Vec::new();

    for entry in &parsed.entries {
        match entry.section {
            DeckSection::Deck => deck_count += entry.quantity,
            DeckSection::Sideboard => sideboard_count += entry.quantity,
            DeckSection::Commander => commander_count += entry.quantity,
            DeckSection::Companion => {}
        }

        let mut flags = Vec::new();
        let mut note = None;
        let mut resolved_name = None;
        let mut resolved_oracle_id = None;
        let mut resolved_printing_id = None;
        let mut face_count = 1u32;
        let mut card_detail_opt = None;

        // Section allowance check
        if !deck_rules.allows_section(entry.section) {
            problems.push(ValidationProblem {
                target: format!("Line {}", entry.line_number),
                line_number: Some(entry.line_number),
                message: format!(
                    "The {} format does not allow cards in the {:?} section.",
                    format.display_name(),
                    entry.section
                ),
                is_unknown: false,
                unknown_name: None,
                candidates: None,
            });
        }

        if let Some(database) = db {
            // Attempt lookup by specific set and collector number first if provided
            let mut found_printing = None;
            if let (Some(set), Some(num)) = (&entry.set, &entry.collector_number) {
                if let Ok(Some((oid, pid))) = database.find_by_set_number(set, num) {
                    found_printing = Some((oid, pid));
                } else {
                    note = Some(format!(
                        "Printing ({}) {} not found; using default printing.",
                        set.to_uppercase(),
                        num
                    ));
                }
            }

            let oracle_id_opt = if let Some((oid, pid)) = found_printing {
                resolved_printing_id = Some(pid);
                Some(oid)
            } else {
                match database.find_by_name(&entry.name) {
                    Ok(ids) if ids.len() == 1 => Some(ids[0].clone()),
                    Ok(ids) if ids.len() > 1 => {
                        // Ambiguous name
                        flags.push("Unknown".to_string());
                        let mut candidates = Vec::new();
                        for cid in &ids {
                            if let Ok(Some(c)) = database.get_card(cid) {
                                candidates.push(c.name);
                            }
                        }
                        problems.push(ValidationProblem {
                            target: format!("Line {}", entry.line_number),
                            line_number: Some(entry.line_number),
                            message: format!(
                                "\"{}\" is ambiguous between multiple cards.",
                                entry.name
                            ),
                            is_unknown: true,
                            unknown_name: Some(entry.name.clone()),
                            candidates: Some(candidates),
                        });
                        None
                    }
                    _ => {
                        // Not in card data
                        flags.push("Unknown".to_string());
                        problems.push(ValidationProblem {
                            target: format!("Line {}", entry.line_number),
                            line_number: Some(entry.line_number),
                            message: format!("\"{}\" is not in the card data.", entry.name),
                            is_unknown: true,
                            unknown_name: Some(entry.name.clone()),
                            candidates: None,
                        });
                        None
                    }
                }
            };

            if let Some(oid) = oracle_id_opt {
                if let Ok(Some(card)) = database.get_card(&oid) {
                    resolved_name = Some(card.name.clone());
                    resolved_oracle_id = Some(oid.clone());
                    face_count = card.faces.len().max(1) as u32;
                    if resolved_printing_id.is_none() {
                        resolved_printing_id = Some(card.default_printing_id.clone());
                    }

                    distinct_oracle_ids.insert(oid.clone());

                    // Legality check
                    let mut is_restricted = false;
                    if let Some(scryfall_key) = deck_rules.legality_key {
                        let status = card
                            .legalities
                            .get(scryfall_key)
                            .map(|s| s.as_str())
                            .unwrap_or("not_legal");

                        if status == "restricted" {
                            is_restricted = true;
                        } else if status == "banned" {
                            flags.push("Illegal".to_string());
                            problems.push(ValidationProblem {
                                target: format!("Line {}", entry.line_number),
                                line_number: Some(entry.line_number),
                                message: format!(
                                    "{} is banned in {}.",
                                    card.name,
                                    format.display_name()
                                ),
                                is_unknown: false,
                                unknown_name: None,
                                candidates: None,
                            });
                        } else if status != "legal" {
                            flags.push("Illegal".to_string());
                            problems.push(ValidationProblem {
                                target: format!("Line {}", entry.line_number),
                                line_number: Some(entry.line_number),
                                message: format!(
                                    "{} is not legal in {}.",
                                    card.name,
                                    format.display_name()
                                ),
                                is_unknown: false,
                                unknown_name: None,
                                candidates: None,
                            });
                        }
                    }

                    // Track for copy limit across deck and sideboard
                    let stats = card_stats.entry(oid.clone()).or_insert_with(|| CardStats {
                        total_qty: 0,
                        first_line: entry.line_number,
                        name: card.name.clone(),
                        type_line: card.type_line.clone(),
                        oracle_text: card.oracle_text.clone(),
                        is_restricted,
                    });
                    stats.total_qty += entry.quantity;

                    card_detail_opt = Some(card);
                }
            } else {
                distinct_unknown_names.insert(fold_name(&entry.name));
            }
        } else {
            // Without database: every card is unknown
            flags.push("Unknown".to_string());
            distinct_unknown_names.insert(fold_name(&entry.name));
            problems.push(ValidationProblem {
                target: format!("Line {}", entry.line_number),
                line_number: Some(entry.line_number),
                message: format!("\"{}\" is not in the card data.", entry.name),
                is_unknown: true,
                unknown_name: Some(entry.name.clone()),
                candidates: None,
            });
        }

        // Support status
        let support = match &resolved_oracle_id {
            Some(oid) => evaluate_support_status(oid, db),
            None => SupportStatus::Unimplemented("The card is unknown.".to_string()),
        };

        if matches!(support, SupportStatus::Unimplemented(_)) {
            flags.push("Not impl.".to_string());
        }

        entry_details.push(EntryDetail {
            line_number: entry.line_number,
            section: entry.section,
            quantity: entry.quantity,
            typed_name: entry.name.clone(),
            card: card_detail_opt,
        });

        resolved_entries.push(ResolvedDeckEntry {
            line_number: entry.line_number,
            section: entry.section,
            quantity: entry.quantity,
            typed_name: entry.name.clone(),
            resolved_name,
            oracle_id: resolved_oracle_id,
            printing_id: resolved_printing_id,
            face_count,
            flags,
            support_status: support,
            note,
        });
    }

    // 2. Check copy limits across deck and sideboard
    let mut over_limit_oracle_ids = HashSet::new();
    for (oid, stats) in &card_stats {
        if let Some(limit) = card_copy_limit(
            format,
            &stats.name,
            &stats.type_line,
            &stats.oracle_text,
            stats.is_restricted,
        ) && stats.total_qty > limit
        {
            over_limit_oracle_ids.insert(oid.clone());
            let message = if deck_rules.commander.is_some() {
                format!(
                    "Line {}: {} copies of {}. The limit is {} (rule 903.5b).",
                    stats.first_line, stats.total_qty, stats.name, limit
                )
            } else {
                format!(
                    "{} copies of {}. The limit is {}.",
                    stats.total_qty, stats.name, limit
                )
            };
            problems.push(ValidationProblem {
                target: format!("Line {}", stats.first_line),
                line_number: Some(stats.first_line),
                message,
                is_unknown: false,
                unknown_name: None,
                candidates: None,
            });
        }
    }

    // Mark entries that exceeded copy limits as Illegal
    for entry in &mut resolved_entries {
        if let Some(oid) = &entry.oracle_id
            && over_limit_oracle_ids.contains(oid)
            && !entry.flags.contains(&"Illegal".to_string())
        {
            entry.flags.insert(0, "Illegal".to_string());
        }
    }

    // 3. Deck and sideboard size limits
    if let Some(cmd_rules) = &deck_rules.commander {
        let total = if cmd_rules.count_includes_commander {
            deck_count + commander_count
        } else {
            deck_count
        };
        if total != deck_rules.min_size {
            let rule_no = if format == FormatKey::Brawl {
                "rule 903.12d"
            } else {
                "rule 903.5a"
            };
            problems.push(ValidationProblem {
                target: "Deck".to_string(),
                line_number: None,
                message: format!(
                    "{} cards. {} decks must have exactly {} cards ({}).",
                    total,
                    format.display_name(),
                    deck_rules.min_size,
                    rule_no
                ),
                is_unknown: false,
                unknown_name: None,
                candidates: None,
            });
        }
        if sideboard_count > 0 && deck_rules.sideboard_max == Some(0) {
            problems.push(ValidationProblem {
                target: "Sideboard".to_string(),
                line_number: None,
                message: format!(
                    "{} decks do not have a sideboard (rule 903.5f).",
                    format.display_name()
                ),
                is_unknown: false,
                unknown_name: None,
                candidates: None,
            });
        }
    } else if deck_rules.min_size > 0 {
        if deck_count < deck_rules.min_size {
            problems.push(ValidationProblem {
                target: "Deck".to_string(),
                line_number: None,
                message: format!(
                    "{} cards. The minimum is {}.",
                    deck_count, deck_rules.min_size
                ),
                is_unknown: false,
                unknown_name: None,
                candidates: None,
            });
        }
        if let Some(max_sb) = deck_rules.sideboard_max
            && sideboard_count > max_sb
        {
            problems.push(ValidationProblem {
                target: "Sideboard".to_string(),
                line_number: None,
                message: format!(
                    "{} cards. The maximum sideboard size is {}.",
                    sideboard_count, max_sb
                ),
                is_unknown: false,
                unknown_name: None,
                candidates: None,
            });
        }
    }

    // 4. Commander rules (eligibility, count, pair validation, color identity, basic land types)
    let mut illegal_lines = HashSet::new();

    if let Some(cmd_rules) = &deck_rules.commander {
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
            problems.push(ValidationProblem {
                target: "Commander".to_string(),
                line_number: None,
                message: format!(
                    "{} decks must have a commander ({}).",
                    format.display_name(),
                    rule_no
                ),
                is_unknown: false,
                unknown_name: None,
                candidates: None,
            });
        } else if commander_count > 2 {
            problems.push(ValidationProblem {
                target: "Commander".to_string(),
                line_number: None,
                message: format!(
                    "{} decks cannot have more than two commanders (rule 903.3).",
                    format.display_name()
                ),
                is_unknown: false,
                unknown_name: None,
                candidates: None,
            });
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
                        problems.push(ValidationProblem {
                            target: "Commander".to_string(),
                            line_number: None,
                            message: err_msg,
                            is_unknown: false,
                            unknown_name: None,
                            candidates: None,
                        });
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
                problems.push(ValidationProblem {
                    target: format!("Line {}", cmd_entry.line_number),
                    line_number: Some(cmd_entry.line_number),
                    message: format!(
                        "Line {}: {} has quantity {}. Commander decks allow only one copy of each commander (rule 903.5b).",
                        cmd_entry.line_number, cmd_entry.typed_name, cmd_entry.quantity
                    ),
                    is_unknown: false,
                    unknown_name: None,
                    candidates: None,
                });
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
                    problems.push(ValidationProblem {
                        target: format!("Line {}", cmd_entry.line_number),
                        line_number: Some(cmd_entry.line_number),
                        message: format!(
                            "Line {}: {} is not eligible to be a commander ({}).",
                            cmd_entry.line_number, card.name, rule_no
                        ),
                        is_unknown: false,
                        unknown_name: None,
                        candidates: None,
                    });
                    illegal_lines.insert(cmd_entry.line_number);
                }
            }
        }

        // Color identity and basic land type checks
        if commander_count > 0 {
            let mut combined_identity = HashSet::new();
            for cmd_entry in &commander_entries {
                if let Some(card) = &cmd_entry.card {
                    for c in &card.color_identity {
                        combined_identity.insert(c.to_uppercase());
                    }
                }
            }

            let mut all_basic_land_types: HashSet<&'static str> = HashSet::new();
            if cmd_rules.colorless_commander_basics && combined_identity.is_empty() {
                for entry in &entry_details {
                    if entry.section == DeckSection::Deck
                        && let Some(card) = &entry.card
                    {
                        let is_basic = card
                            .type_line
                            .split_whitespace()
                            .any(|w| w.eq_ignore_ascii_case("Basic"));
                        if is_basic {
                            for (blt, _) in get_basic_land_types(card) {
                                all_basic_land_types.insert(blt);
                            }
                        }
                    }
                }
            }

            for entry in &entry_details {
                if entry.section == DeckSection::Commander {
                    continue;
                }
                if let Some(card) = &entry.card {
                    let mut already_flagged = false;
                    let basic_types = get_basic_land_types(card);
                    for (blt, color) in &basic_types {
                        if !combined_identity.contains(*color) {
                            let is_basic = card
                                .type_line
                                .split_whitespace()
                                .any(|w| w.eq_ignore_ascii_case("Basic"));
                            if cmd_rules.colorless_commander_basics
                                && combined_identity.is_empty()
                                && is_basic
                            {
                                if all_basic_land_types.len() > 1 {
                                    problems.push(ValidationProblem {
                                        target: format!("Line {}", entry.line_number),
                                        line_number: Some(entry.line_number),
                                        message: format!(
                                            "Line {}: {} has basic land type {} but Brawl decks with a colorless commander may only contain basic lands of one type (rule 903.12e).",
                                            entry.line_number, card.name, blt
                                        ),
                                        is_unknown: false,
                                        unknown_name: None,
                                        candidates: None,
                                    });
                                    illegal_lines.insert(entry.line_number);
                                    already_flagged = true;
                                }
                            } else {
                                problems.push(ValidationProblem {
                                    target: format!("Line {}", entry.line_number),
                                    line_number: Some(entry.line_number),
                                    message: format!(
                                        "Line {}: {} has basic land type {} that produces {} outside the commander's color identity (rule 903.5d).",
                                        entry.line_number, card.name, blt, color
                                    ),
                                    is_unknown: false,
                                    unknown_name: None,
                                    candidates: None,
                                });
                                illegal_lines.insert(entry.line_number);
                                already_flagged = true;
                            }
                        }
                    }

                    if !already_flagged {
                        for c in &card.color_identity {
                            if !combined_identity.contains(&c.to_uppercase()) {
                                problems.push(ValidationProblem {
                                    target: format!("Line {}", entry.line_number),
                                    line_number: Some(entry.line_number),
                                    message: format!(
                                        "Line {}: {} has color identity [{}] outside the commander's color identity (rule 903.5c).",
                                        entry.line_number,
                                        card.name,
                                        card.color_identity.join(", ")
                                    ),
                                    is_unknown: false,
                                    unknown_name: None,
                                    candidates: None,
                                });
                                illegal_lines.insert(entry.line_number);
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    // 5. Companion rules (rule 702.139)
    let companion_entries: Vec<&EntryDetail> = entry_details
        .iter()
        .filter(|e| e.section == DeckSection::Companion)
        .collect();
    let companion_count: u32 = companion_entries.iter().map(|e| e.quantity).sum();

    if companion_count > 1 {
        problems.push(ValidationProblem {
            target: "Companion".to_string(),
            line_number: None,
            message: "Only one companion is allowed (rule 702.139a).".to_string(),
            is_unknown: false,
            unknown_name: None,
            candidates: None,
        });
        for comp_entry in &companion_entries {
            illegal_lines.insert(comp_entry.line_number);
        }
    }

    for comp_entry in &companion_entries {
        if comp_entry.quantity > 1 {
            problems.push(ValidationProblem {
                target: format!("Line {}", comp_entry.line_number),
                line_number: Some(comp_entry.line_number),
                message: format!(
                    "Line {}: Companion section allows only one copy (rule 702.139a).",
                    comp_entry.line_number
                ),
                is_unknown: false,
                unknown_name: None,
                candidates: None,
            });
            illegal_lines.insert(comp_entry.line_number);
        }

        if let Some(card) = &comp_entry.card {
            let cond_opt = parse_companion_condition(&card.oracle_text).or_else(|| {
                card.faces
                    .iter()
                    .find_map(|f| parse_companion_condition(&f.oracle_text))
            });

            match cond_opt {
                None => {
                    problems.push(ValidationProblem {
                        target: format!("Line {}", comp_entry.line_number),
                        line_number: Some(comp_entry.line_number),
                        message: format!(
                            "Line {}: {} does not have the companion ability (rule 702.139).",
                            comp_entry.line_number, card.name
                        ),
                        is_unknown: false,
                        unknown_name: None,
                        candidates: None,
                    });
                    illegal_lines.insert(comp_entry.line_number);
                }
                Some(CompanionCondition::Unknown(shape)) => {
                    problems.push(ValidationProblem {
                        target: format!("Line {}", comp_entry.line_number),
                        line_number: Some(comp_entry.line_number),
                        message: format!(
                            "Warning: companion condition not checked: '{}' (rule 702.139).",
                            shape
                        ),
                        is_unknown: false,
                        unknown_name: None,
                        candidates: None,
                    });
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
                        problems.push(ValidationProblem {
                            target: format!("Line {}", comp_entry.line_number),
                            line_number: Some(comp_entry.line_number),
                            message: format!(
                                "Line {}: {} fails companion condition: {} (rule 702.139).",
                                comp_entry.line_number, card.name, err_msg
                            ),
                            is_unknown: false,
                            unknown_name: None,
                            candidates: None,
                        });
                        illegal_lines.insert(comp_entry.line_number);
                    }
                }
            }
        }
    }

    for entry in &mut resolved_entries {
        if illegal_lines.contains(&entry.line_number)
            && !entry.flags.contains(&"Illegal".to_string())
        {
            entry.flags.insert(0, "Illegal".to_string());
        }
    }

    let illegal_count = resolved_entries
        .iter()
        .filter(|e| e.flags.iter().any(|f| f == "Illegal"))
        .count() as u32;

    let total_distinct = (distinct_oracle_ids.len() + distinct_unknown_names.len()) as u32;
    let not_implemented_distinct = resolved_entries
        .iter()
        .filter(|e| !matches!(e.support_status, SupportStatus::Implemented))
        .map(|e| e.oracle_id.as_deref().unwrap_or(&e.typed_name))
        .collect::<HashSet<_>>()
        .len() as u32;

    let totals = ValidationTotals {
        deck_count,
        sideboard_count,
        commander_count,
        unknown_count: distinct_unknown_names.len() as u32,
        illegal_count,
        not_implemented_distinct,
        total_distinct_cards: total_distinct,
        problems_count: problems.len() as u32,
    };

    ValidationReport {
        format,
        entries: resolved_entries,
        problems,
        totals,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decklist::parse_decklist;
    use tempfile::tempdir;

    fn make_test_card(
        oracle_id: &str,
        name: &str,
        type_line: &str,
        oracle_text: &str,
        power: Option<&str>,
        toughness: Option<&str>,
        color_identity: Vec<&str>,
    ) -> serde_json::Value {
        serde_json::json!({
            "id": format!("print-{oracle_id}"),
            "oracle_id": oracle_id,
            "name": name,
            "layout": "normal",
            "mana_cost": "{2}",
            "cmc": 2.0,
            "type_line": type_line,
            "oracle_text": oracle_text,
            "power": power,
            "toughness": toughness,
            "color_identity": color_identity,
            "legalities": {
                "commander": "legal",
                "brawl": "legal",
                "modern": "legal"
            },
            "set": "tst",
            "collector_number": oracle_id,
        })
    }

    #[test]
    fn test_is_eligible_commander() {
        let tmp = tempdir().expect("tempdir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");

        let legend_creature = make_test_card(
            "00000000-0000-0000-0000-000000000001",
            "Synthetic Hero",
            "Legendary Creature - Human Soldier",
            "",
            Some("2"),
            Some("2"),
            vec!["W"],
        );
        db.insert_card_json(&legend_creature).expect("insert");
        let card = db
            .get_card("00000000-0000-0000-0000-000000000001")
            .unwrap()
            .unwrap();
        assert!(is_eligible_commander(&card, false));

        let non_legend = make_test_card(
            "00000000-0000-0000-0000-000000000002",
            "Synthetic Soldier",
            "Creature - Human Soldier",
            "",
            Some("1"),
            Some("1"),
            vec!["W"],
        );
        db.insert_card_json(&non_legend).expect("insert");
        let card = db
            .get_card("00000000-0000-0000-0000-000000000002")
            .unwrap()
            .unwrap();
        assert!(!is_eligible_commander(&card, false));

        let legend_vehicle = make_test_card(
            "00000000-0000-0000-0000-000000000003",
            "Synthetic Sky Skiff",
            "Legendary Artifact - Vehicle",
            "Crew 1",
            Some("3"),
            Some("3"),
            vec![],
        );
        db.insert_card_json(&legend_vehicle).expect("insert");
        let card = db
            .get_card("00000000-0000-0000-0000-000000000003")
            .unwrap()
            .unwrap();
        assert!(is_eligible_commander(&card, false));

        let legend_planeswalker = make_test_card(
            "00000000-0000-0000-0000-000000000004",
            "Synthetic Walker",
            "Legendary Planeswalker - Walker",
            "+1: Draw a synthetic card.",
            None,
            None,
            vec!["U"],
        );
        db.insert_card_json(&legend_planeswalker).expect("insert");
        let card = db
            .get_card("00000000-0000-0000-0000-000000000004")
            .unwrap()
            .unwrap();
        assert!(!is_eligible_commander(&card, false)); // Ineligible in regular Commander
        assert!(is_eligible_commander(&card, true)); // Eligible in Brawl

        let walker_commander = make_test_card(
            "00000000-0000-0000-0000-000000000005",
            "Synthetic Special Walker",
            "Legendary Planeswalker - Walker",
            "Synthetic Special Walker can be your commander.",
            None,
            None,
            vec!["B"],
        );
        db.insert_card_json(&walker_commander).expect("insert");
        let card = db
            .get_card("00000000-0000-0000-0000-000000000005")
            .unwrap()
            .unwrap();
        assert!(is_eligible_commander(&card, false)); // Eligible because of text (rule 903.3a)
    }

    #[test]
    fn test_basic_land_types_helper() {
        let tmp = tempdir().expect("tempdir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");

        let plains = make_test_card(
            "00000000-0000-0000-0000-000000000010",
            "Synthetic Plains",
            "Basic Land - Plains",
            "",
            None,
            None,
            vec!["W"],
        );
        db.insert_card_json(&plains).expect("insert");
        let card = db
            .get_card("00000000-0000-0000-0000-000000000010")
            .unwrap()
            .unwrap();
        assert_eq!(get_basic_land_types(&card), vec![("Plains", "W")]);

        let dual = make_test_card(
            "00000000-0000-0000-0000-000000000011",
            "Synthetic Tundra",
            "Land - Plains Island",
            "",
            None,
            None,
            vec!["W", "U"],
        );
        db.insert_card_json(&dual).expect("insert");
        let card = db
            .get_card("00000000-0000-0000-0000-000000000011")
            .unwrap()
            .unwrap();
        assert_eq!(
            get_basic_land_types(&card),
            vec![("Plains", "W"), ("Island", "U")]
        );

        let wastes = make_test_card(
            "00000000-0000-0000-0000-000000000012",
            "Synthetic Wastes",
            "Basic Land",
            "{T}: Add {C}.",
            None,
            None,
            vec![],
        );
        db.insert_card_json(&wastes).expect("insert");
        let card = db
            .get_card("00000000-0000-0000-0000-000000000012")
            .unwrap()
            .unwrap();
        assert!(get_basic_land_types(&card).is_empty());
    }

    #[test]
    fn test_commander_validation_rules() {
        let tmp = tempdir().expect("tempdir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");

        // Insert test cards
        db.insert_card_json(&make_test_card(
            "00000000-0000-0000-0000-000000000101",
            "White Commander",
            "Legendary Creature - Soldier",
            "",
            Some("3"),
            Some("3"),
            vec!["W"],
        ))
        .unwrap();

        db.insert_card_json(&make_test_card(
            "00000000-0000-0000-0000-000000000102",
            "White Knight",
            "Creature - Knight",
            "",
            Some("2"),
            Some("2"),
            vec!["W"],
        ))
        .unwrap();

        db.insert_card_json(&make_test_card(
            "00000000-0000-0000-0000-000000000103",
            "Blue Mage",
            "Creature - Wizard",
            "",
            Some("1"),
            Some("1"),
            vec!["U"],
        ))
        .unwrap();

        db.insert_card_json(&make_test_card(
            "00000000-0000-0000-0000-000000000104",
            "Synthetic Plains",
            "Basic Land - Plains",
            "",
            None,
            None,
            vec!["W"],
        ))
        .unwrap();

        db.insert_card_json(&make_test_card(
            "00000000-0000-0000-0000-000000000105",
            "Synthetic Mountain",
            "Basic Land - Mountain",
            "",
            None,
            None,
            vec!["R"],
        ))
        .unwrap();

        db.insert_card_json(&make_test_card(
            "00000000-0000-0000-0000-000000000106",
            "Synthetic Island",
            "Basic Land - Island",
            "",
            None,
            None,
            vec!["U"],
        ))
        .unwrap();

        db.insert_card_json(&make_test_card(
            "00000000-0000-0000-0000-000000000107",
            "Colorless Golem",
            "Legendary Artifact Creature - Golem",
            "",
            Some("4"),
            Some("4"),
            vec![],
        ))
        .unwrap();

        db.insert_card_json(&make_test_card(
            "00000000-0000-0000-0000-000000000108",
            "Plain Walker",
            "Legendary Planeswalker - Walker",
            "",
            None,
            None,
            vec!["W"],
        ))
        .unwrap();

        // 1. Rule 903.5a: Commander deck must have exactly 100 cards
        let deck_99 = "Commander\n1 White Commander\nDeck\n98 Synthetic Plains";
        let parsed = parse_decklist(deck_99);
        let report = validate_deck(&parsed, FormatKey::Commander, Some(&db));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.message.contains("99 cards") && p.message.contains("rule 903.5a"))
        );

        // 100 cards exact is legal for size
        let deck_100 = "Commander\n1 White Commander\nDeck\n99 Synthetic Plains";
        let parsed = parse_decklist(deck_100);
        let report = validate_deck(&parsed, FormatKey::Commander, Some(&db));
        assert!(
            !report
                .problems
                .iter()
                .any(|p| p.message.contains("rule 903.5a"))
        );

        // 2. Rule 903.5b: Singleton non-basic cards
        let deck_duplicate =
            "Commander\n1 White Commander\nDeck\n2 White Knight\n97 Synthetic Plains";
        let parsed = parse_decklist(deck_duplicate);
        let report = validate_deck(&parsed, FormatKey::Commander, Some(&db));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.message.contains("White Knight") && p.message.contains("rule 903.5b"))
        );

        // 3. Rule 903.3 / 903.12c: Commander eligibility
        let deck_bad_cmd = "Commander\n1 White Knight\nDeck\n99 Synthetic Plains";
        let parsed = parse_decklist(deck_bad_cmd);
        let report = validate_deck(&parsed, FormatKey::Commander, Some(&db));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.message.contains("White Knight is not eligible")
                    && p.message.contains("rule 903.3"))
        );

        // Planeswalker in regular Commander fails 903.3
        let deck_pw_cmd = "Commander\n1 Plain Walker\nDeck\n99 Synthetic Plains";
        let parsed = parse_decklist(deck_pw_cmd);
        let report = validate_deck(&parsed, FormatKey::Commander, Some(&db));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.message.contains("rule 903.3"))
        );

        // Planeswalker in Brawl is legal (rule 903.12c) and Brawl size is 60 (rule 903.12d)
        let deck_brawl = "Commander\n1 Plain Walker\nDeck\n59 Synthetic Plains";
        let parsed = parse_decklist(deck_brawl);
        let report = validate_deck(&parsed, FormatKey::Brawl, Some(&db));
        assert!(
            !report
                .problems
                .iter()
                .any(|p| p.message.contains("rule 903.12c"))
        );
        assert!(
            !report
                .problems
                .iter()
                .any(|p| p.message.contains("rule 903.12d"))
        );

        // 4. Rule 903.5c: Color identity check
        let deck_off_color = "Commander\n1 White Commander\nDeck\n1 Blue Mage\n98 Synthetic Plains";
        let parsed = parse_decklist(deck_off_color);
        let report = validate_deck(&parsed, FormatKey::Commander, Some(&db));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.message.contains("Blue Mage") && p.message.contains("rule 903.5c"))
        );

        // 5. Rule 903.5d: Basic land type producing outside color
        let deck_bad_land =
            "Commander\n1 White Commander\nDeck\n1 Synthetic Mountain\n98 Synthetic Plains";
        let parsed = parse_decklist(deck_bad_land);
        let report = validate_deck(&parsed, FormatKey::Commander, Some(&db));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.message.contains("Synthetic Mountain")
                    && p.message.contains("rule 903.5d"))
        );

        // In regular Commander, colorless commander cannot have Plains (rule 903.5d)
        let deck_colorless_cmd = "Commander\n1 Colorless Golem\nDeck\n99 Synthetic Plains";
        let parsed = parse_decklist(deck_colorless_cmd);
        let report = validate_deck(&parsed, FormatKey::Commander, Some(&db));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.message.contains("rule 903.5d"))
        );

        // 6. Rule 903.12e: Brawl colorless commander basics
        // In Brawl, colorless commander with all Plains is legal
        let brawl_colorless_legal = "Commander\n1 Colorless Golem\nDeck\n59 Synthetic Plains";
        let parsed = parse_decklist(brawl_colorless_legal);
        let report = validate_deck(&parsed, FormatKey::Brawl, Some(&db));
        assert!(
            !report
                .problems
                .iter()
                .any(|p| p.message.contains("rule 903.12e") || p.message.contains("rule 903.5d"))
        );

        // In Brawl, colorless commander with Plains AND Islands violates rule 903.12e
        let brawl_colorless_illegal =
            "Commander\n1 Colorless Golem\nDeck\n30 Synthetic Plains\n29 Synthetic Island";
        let parsed = parse_decklist(brawl_colorless_illegal);
        let report = validate_deck(&parsed, FormatKey::Brawl, Some(&db));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.message.contains("rule 903.12e"))
        );

        // 7. Rule 903.5f: Sideboard not allowed in Commander
        let deck_sideboard =
            "Commander\n1 White Commander\nDeck\n99 Synthetic Plains\nSideboard\n1 White Knight";
        let parsed = parse_decklist(deck_sideboard);
        let report = validate_deck(&parsed, FormatKey::Commander, Some(&db));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.message.contains("rule 903.5f"))
        );
    }

    #[test]
    fn test_companion_condition_parsing() {
        assert_eq!(
            parse_companion_condition(
                "Companion - Each nonland card in your starting deck has a different name."
            ),
            Some(CompanionCondition::SingletonNonland)
        );
        assert_eq!(
            parse_companion_condition(
                "Companion - Your starting deck contains only cards with even mana values."
            ),
            Some(CompanionCondition::EvenManaValues)
        );
        assert_eq!(
            parse_companion_condition(
                "Companion - Your starting deck contains only cards with odd mana values and land cards."
            ),
            Some(CompanionCondition::OddManaValuesAndLands)
        );
        assert_eq!(
            parse_companion_condition(
                "Companion - Your starting deck contains only cards with mana value 3 or greater and land cards."
            ),
            Some(CompanionCondition::MinManaValueAndLands(3))
        );
        assert_eq!(
            parse_companion_condition(
                "Companion - Each permanent card in your starting deck has mana value 2 or less."
            ),
            Some(CompanionCondition::MaxPermanentManaValue(2))
        );
        assert_eq!(
            parse_companion_condition(
                "Companion - Each creature card in your starting deck is a Cat, Elemental, Nightmare, Dinosaur, or Beast card."
            ),
            Some(CompanionCondition::CreatureTypes(vec![
                "cat".to_string(),
                "elemental".to_string(),
                "nightmare".to_string(),
                "dinosaur".to_string(),
                "beast".to_string()
            ]))
        );
        assert_eq!(
            parse_companion_condition(
                "Companion - Each nonland card in your starting deck shares a card type."
            ),
            Some(CompanionCondition::SharedCardType)
        );
        assert_eq!(
            parse_companion_condition(
                "Companion - Each permanent card in your starting deck has an activated ability."
            ),
            Some(CompanionCondition::PermanentsHaveActivatedAbility)
        );
        assert_eq!(
            parse_companion_condition(
                "Companion - No card in your starting deck has more than one of the same mana symbol in its mana cost."
            ),
            Some(CompanionCondition::NoDuplicateManaSymbols)
        );
        assert_eq!(
            parse_companion_condition(
                "Companion - Your starting deck contains at least twenty cards more than the minimum deck size."
            ),
            Some(CompanionCondition::ExtraDeckSize(20))
        );
        assert_eq!(
            parse_companion_condition(
                "Companion - Your starting deck contains only nostalgic cards."
            ),
            Some(CompanionCondition::Unknown(
                "Companion - Your starting deck contains only nostalgic cards.".to_string()
            ))
        );
    }

    #[test]
    fn test_commander_partner_pair_validation() {
        let tmp = tempdir().expect("tempdir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");

        let p_alpha = make_test_card(
            "p-01",
            "Partner Alpha",
            "Legendary Creature - Human",
            "Partner",
            Some("2"),
            Some("2"),
            vec!["R"],
        );
        let p_beta = make_test_card(
            "p-02",
            "Partner Beta",
            "Legendary Creature - Human",
            "Partner",
            Some("2"),
            Some("2"),
            vec!["U"],
        );
        let p_sol = make_test_card(
            "p-03",
            "Bonded Sol",
            "Legendary Creature - Cleric",
            "Partner with Bonded Luna",
            Some("2"),
            Some("2"),
            vec!["W"],
        );
        let p_luna = make_test_card(
            "p-04",
            "Bonded Luna",
            "Legendary Creature - Rogue",
            "Partner with Bonded Sol",
            Some("2"),
            Some("2"),
            vec!["B"],
        );
        let p_wrong = make_test_card(
            "p-05",
            "Bonded Terra",
            "Legendary Creature - Warrior",
            "Partner with Someone Else",
            Some("2"),
            Some("2"),
            vec!["G"],
        );
        let ff_1 = make_test_card(
            "p-06",
            "Friend One",
            "Legendary Creature - Human",
            "Partner - Friends forever",
            Some("2"),
            Some("2"),
            vec!["W"],
        );
        let ff_2 = make_test_card(
            "p-07",
            "Friend Two",
            "Legendary Creature - Human",
            "Partner - Friends forever",
            Some("2"),
            Some("2"),
            vec!["B"],
        );
        let cs_1 = make_test_card(
            "p-08",
            "Char One",
            "Legendary Creature - Ninja",
            "Partner - Character select",
            Some("2"),
            Some("2"),
            vec!["U"],
        );
        let folk_hero = make_test_card(
            "p-09",
            "Folk Hero",
            "Legendary Creature - Peasant",
            "Choose a Background",
            Some("2"),
            Some("2"),
            vec!["G"],
        );
        let bg_heritage = make_test_card(
            "p-10",
            "Noble Heritage",
            "Legendary Enchantment - Background",
            "Commander creatures you own get +1/+1.",
            None,
            None,
            vec!["W"],
        );
        let doc_comp = make_test_card(
            "p-11",
            "Time Traveler",
            "Legendary Creature - Human",
            "Doctor's companion",
            Some("2"),
            Some("2"),
            vec!["U"],
        );
        let time_lord_doc = make_test_card(
            "p-12",
            "The Professor",
            "Legendary Creature - Time Lord Doctor",
            "Vigilance",
            Some("3"),
            Some("4"),
            vec!["W", "U"],
        );
        let normal_legend = make_test_card(
            "p-13",
            "Normal Legend",
            "Legendary Creature - Knight",
            "",
            Some("2"),
            Some("2"),
            vec!["W"],
        );

        for c in [
            &p_alpha,
            &p_beta,
            &p_sol,
            &p_luna,
            &p_wrong,
            &ff_1,
            &ff_2,
            &cs_1,
            &folk_hero,
            &bg_heritage,
            &doc_comp,
            &time_lord_doc,
            &normal_legend,
        ] {
            db.insert_card_json(c).expect("insert");
        }

        let c_alpha = db.get_card("p-01").unwrap().unwrap();
        let c_beta = db.get_card("p-02").unwrap().unwrap();
        let c_sol = db.get_card("p-03").unwrap().unwrap();
        let c_luna = db.get_card("p-04").unwrap().unwrap();
        let c_wrong = db.get_card("p-05").unwrap().unwrap();
        let c_ff1 = db.get_card("p-06").unwrap().unwrap();
        let c_ff2 = db.get_card("p-07").unwrap().unwrap();
        let c_cs1 = db.get_card("p-08").unwrap().unwrap();
        let c_folk = db.get_card("p-09").unwrap().unwrap();
        let c_bg = db.get_card("p-10").unwrap().unwrap();
        let c_doc_comp = db.get_card("p-11").unwrap().unwrap();
        let c_doctor = db.get_card("p-12").unwrap().unwrap();
        let c_normal = db.get_card("p-13").unwrap().unwrap();

        // Plain partner pair is valid (rule 702.124a)
        assert!(validate_commander_pair(&c_alpha, &c_beta).is_ok());

        // Partner with reciprocal pair is valid (rule 702.124f)
        assert!(validate_commander_pair(&c_sol, &c_luna).is_ok());

        // Partner with non-reciprocal fails (rule 702.124f)
        assert!(validate_commander_pair(&c_sol, &c_wrong).is_err());

        // Friends forever pair is valid (rule 702.124g)
        assert!(validate_commander_pair(&c_ff1, &c_ff2).is_ok());

        // Different partner variants fail (rule 702.124)
        assert!(validate_commander_pair(&c_ff1, &c_cs1).is_err());

        // Mixed partner abilities fail (rule 702.124)
        assert!(validate_commander_pair(&c_alpha, &c_ff1).is_err());

        // Choose a Background + Background enchantment is valid (rule 702.124h)
        assert!(validate_commander_pair(&c_folk, &c_bg).is_ok());
        assert!(validate_commander_pair(&c_bg, &c_folk).is_ok());

        // Choose a Background + normal creature fails (rule 702.124h)
        assert!(validate_commander_pair(&c_folk, &c_normal).is_err());

        // Doctor's companion + Time Lord Doctor is valid (rule 702.124m)
        assert!(validate_commander_pair(&c_doc_comp, &c_doctor).is_ok());
        assert!(validate_commander_pair(&c_doctor, &c_doc_comp).is_ok());

        // Doctor's companion + normal creature fails (rule 702.124m)
        assert!(validate_commander_pair(&c_doc_comp, &c_normal).is_err());

        // Two normal commanders fail (rule 702.124)
        assert!(validate_commander_pair(&c_normal, &c_normal).is_err());
    }

    #[test]
    fn test_companion_deck_validation() {
        let tmp = tempdir().expect("tempdir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");

        let lurrus = serde_json::json!({
            "id": "print-comp-01",
            "oracle_id": "comp-01",
            "name": "Synthetic Lurrus",
            "layout": "normal",
            "mana_cost": "{1}{W/B}{W/B}",
            "cmc": 3.0,
            "type_line": "Legendary Creature - Cat Nightmare",
            "oracle_text": "Companion - Each permanent card in your starting deck has mana value 2 or less.",
            "power": "3",
            "toughness": "2",
            "color_identity": ["W", "B"],
            "legalities": { "commander": "legal", "modern": "legal" }
        });

        let cmc2_creature = serde_json::json!({
            "id": "print-perm-02",
            "oracle_id": "perm-02",
            "name": "Synthetic Bear",
            "layout": "normal",
            "mana_cost": "{1}{G}",
            "cmc": 2.0,
            "type_line": "Creature - Bear",
            "oracle_text": "",
            "power": "2",
            "toughness": "2",
            "color_identity": ["G"],
            "legalities": { "commander": "legal", "modern": "legal" }
        });

        let cmc3_creature = serde_json::json!({
            "id": "print-perm-03",
            "oracle_id": "perm-03",
            "name": "Synthetic Elephant",
            "layout": "normal",
            "mana_cost": "{3}",
            "cmc": 3.0,
            "type_line": "Creature - Elephant",
            "oracle_text": "",
            "power": "3",
            "toughness": "3",
            "color_identity": [],
            "legalities": { "commander": "legal", "modern": "legal" }
        });

        let plains = serde_json::json!({
            "id": "print-land-01",
            "oracle_id": "land-01",
            "name": "Synthetic Plains",
            "layout": "normal",
            "mana_cost": "",
            "cmc": 0.0,
            "type_line": "Basic Land - Plains",
            "oracle_text": "{T}: Add {W}.",
            "color_identity": ["W"],
            "legalities": { "commander": "legal", "modern": "legal" }
        });

        let unknown_comp = serde_json::json!({
            "id": "print-comp-02",
            "oracle_id": "comp-02",
            "name": "Synthetic Nostalgic",
            "layout": "normal",
            "mana_cost": "{3}",
            "cmc": 3.0,
            "type_line": "Creature - Chimera",
            "oracle_text": "Companion - Your starting deck contains only nostalgic cards.",
            "power": "3",
            "toughness": "3",
            "color_identity": [],
            "legalities": { "commander": "legal", "modern": "legal" }
        });

        for c in [
            &lurrus,
            &cmc2_creature,
            &cmc3_creature,
            &plains,
            &unknown_comp,
        ] {
            db.insert_card_json(c).expect("insert");
        }

        // 1. Deck obeying Lurrus condition in Modern (all permanents cmc <= 2)
        let legal_modern =
            "Companion\n1 Synthetic Lurrus\nDeck\n4 Synthetic Bear\n56 Synthetic Plains";
        let parsed = parse_decklist(legal_modern);
        let report = validate_deck(&parsed, FormatKey::Modern, Some(&db));
        assert!(
            !report
                .problems
                .iter()
                .any(|p| p.message.contains("rule 702.139"))
        );

        // 2. Deck violating Lurrus condition in Modern (permanent cmc 3 in deck)
        let illegal_modern = "Companion\n1 Synthetic Lurrus\nDeck\n1 Synthetic Elephant\n3 Synthetic Bear\n56 Synthetic Plains";
        let parsed = parse_decklist(illegal_modern);
        let report = validate_deck(&parsed, FormatKey::Modern, Some(&db));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.message.contains("fails companion condition")
                    && p.message.contains("rule 702.139"))
        );

        // 3. Unknown companion condition emits warning without marking illegal
        let unknown_modern = "Companion\n1 Synthetic Nostalgic\nDeck\n60 Synthetic Plains";
        let parsed = parse_decklist(unknown_modern);
        let report = validate_deck(&parsed, FormatKey::Modern, Some(&db));
        assert!(report.problems.iter().any(|p| {
            p.message
                .contains("Warning: companion condition not checked")
                && p.message.contains("rule 702.139")
        }));
        assert_eq!(report.totals.illegal_count, 0);

        // 4. Multiple companions violation (rule 702.139a)
        let multi_comp =
            "Companion\n1 Synthetic Lurrus\n1 Synthetic Nostalgic\nDeck\n60 Synthetic Plains";
        let parsed = parse_decklist(multi_comp);
        let report = validate_deck(&parsed, FormatKey::Modern, Some(&db));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.message.contains("rule 702.139a"))
        );

        // 5. Card without companion in companion section (rule 702.139)
        let not_comp = "Companion\n1 Synthetic Bear\nDeck\n60 Synthetic Plains";
        let parsed = parse_decklist(not_comp);
        let report = validate_deck(&parsed, FormatKey::Modern, Some(&db));
        assert!(report.problems.iter().any(|p| {
            p.message.contains("does not have the companion ability")
                && p.message.contains("rule 702.139")
        }));
    }

    #[test]
    fn test_four_invented_commander_decks_validate_legally() {
        let tmp = tempdir().expect("tempdir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");

        for card_json in fake_scryfall::build_synthetic_cards("http://localhost:8080") {
            db.insert_card_json(&card_json).expect("insert");
        }

        let decks = fake_scryfall::four_invented_commander_decks();
        for (i, deck_text) in decks.iter().enumerate() {
            let parsed = parse_decklist(deck_text);
            assert!(
                parsed.errors.is_empty(),
                "Deck {i} parse errors: {:?}",
                parsed.errors
            );
            let report = validate_deck(&parsed, FormatKey::Commander, Some(&db));
            assert!(
                report.problems.is_empty(),
                "Deck {i} has unexpected problems: {:?}",
                report.problems
            );
            assert_eq!(report.totals.illegal_count, 0, "Deck {i} has illegal cards");
            assert_eq!(report.totals.unknown_count, 0, "Deck {i} has unknown cards");
            assert_eq!(
                report.totals.deck_count + report.totals.commander_count,
                100,
                "Deck {i} does not total 100 cards"
            );
        }
    }
}

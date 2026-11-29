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

struct EntryDetail {
    line_number: usize,
    section: DeckSection,
    quantity: u32,
    typed_name: String,
    card: Option<CardDetail>,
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

    // 4. Commander rules (eligibility, count, color identity, basic land types)
    if let Some(cmd_rules) = &deck_rules.commander {
        let mut illegal_lines = HashSet::new();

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

            if let Some(card) = &cmd_entry.card
                && !is_eligible_commander(card, cmd_rules.allow_planeswalker_commander)
            {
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

        for entry in &mut resolved_entries {
            if illegal_lines.contains(&entry.line_number)
                && !entry.flags.contains(&"Illegal".to_string())
            {
                entry.flags.insert(0, "Illegal".to_string());
            }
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
}

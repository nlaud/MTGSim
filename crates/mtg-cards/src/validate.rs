//! Deck validation against format rules and card database.

use crate::db::CardDatabase;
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
            problems.push(ValidationProblem {
                target: format!("Line {}", stats.first_line),
                line_number: Some(stats.first_line),
                message: format!(
                    "{} copies of {}. The limit is {}.",
                    stats.total_qty, stats.name, limit
                ),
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
            problems.push(ValidationProblem {
                target: "Deck".to_string(),
                line_number: None,
                message: format!(
                    "{} cards. {} decks must have exactly {} cards.",
                    total,
                    format.display_name(),
                    deck_rules.min_size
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
                message: format!("{} decks do not have a sideboard.", format.display_name()),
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

//! Deck validation against format rules and card database.

use crate::commander_deck::{EntryDetail, check_commander_rules, check_companion_rules};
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
    /// Distinct cards that the engine does not support yet.
    pub not_implemented_distinct: u32,
    /// Distinct cards that stay out on purpose.
    pub not_planned_distinct: u32,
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
    /// The colors circled for the card, as letters (rule 207.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub circled: Option<String>,
    /// The card belongs to the Attraction deck and not to the main deck (rule 718.2).
    #[serde(default)]
    #[ts(optional, as = "Option<bool>")]
    pub attraction: bool,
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
    validate_deck_with(parsed, format, db, &DeckChecks::default())
}

/// Facts about a deck that the decklist itself does not carry.
#[derive(Clone, Copy, Debug, Default)]
pub struct DeckChecks<'a> {
    /// The colors chosen for commanders that let their owner choose one (rule 903.4b).
    pub commander_colors: &'a [&'a str],
    /// Pairs of oracle ids with interchangeable names (rule 201.3b).
    pub interchangeable: &'a [(&'a str, &'a str)],
}

/// Validates a decklist together with the choices and facts in `checks`.
pub fn validate_deck_with(
    parsed: &ParsedDecklist,
    format: FormatKey,
    db: Option<&CardDatabase>,
    checks: &DeckChecks,
) -> ValidationReport {
    let pair_map =
        mtg_ir::interchangeable::build_canonical_map(checks.interchangeable.iter().copied());
    let canonical_oid = |oid: &str| -> String {
        let folded = oid.trim().to_lowercase();
        pair_map.get(&folded).cloned().unwrap_or(folded)
    };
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
    // Attraction cards form a deck of their own that does not count toward the deck size
    // (rule 718.2).
    let mut attraction_names: Vec<String> = Vec::new();

    for entry in &parsed.entries {
        let mut attraction = false;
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

                    // Legality check (including interchangeable-name partners under rule 201.3b)
                    let mut is_restricted = false;
                    let group_key = canonical_oid(&oid);
                    if let Some(scryfall_key) = deck_rules.legality_key {
                        let mut status = card
                            .legalities
                            .get(scryfall_key)
                            .map(|s| s.as_str())
                            .unwrap_or("not_legal");

                        if pair_map.contains_key(&oid.trim().to_lowercase()) {
                            for (partner_oid, k) in &pair_map {
                                if k == &group_key
                                    && partner_oid != &oid.trim().to_lowercase()
                                    && let Ok(Some(partner)) = database.get_card(partner_oid)
                                {
                                    let p_status = partner
                                        .legalities
                                        .get(scryfall_key)
                                        .map(|s| s.as_str())
                                        .unwrap_or("not_legal");
                                    if p_status == "banned" {
                                        status = "banned";
                                        break;
                                    } else if p_status == "restricted" && status != "banned" {
                                        status = "restricted";
                                    } else if p_status == "legal" && status == "not_legal" {
                                        status = "legal";
                                    }
                                }
                            }
                        }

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
                    // Cards with interchangeable names have the same name here (rule 201.3b).
                    let stats = card_stats.entry(group_key).or_insert_with(|| CardStats {
                        total_qty: 0,
                        first_line: entry.line_number,
                        name: card.name.clone(),
                        type_line: card.type_line.clone(),
                        oracle_text: card.oracle_text.clone(),
                        is_restricted,
                    });
                    stats.is_restricted |= is_restricted;
                    stats.total_qty += entry.quantity;
                    if entry.section == DeckSection::Deck
                        && card
                            .type_line
                            .split_whitespace()
                            .any(|w| w.eq_ignore_ascii_case("Attraction"))
                    {
                        attraction = true;
                        deck_count = deck_count.saturating_sub(entry.quantity);
                        for _ in 0..entry.quantity {
                            attraction_names.push(card.name.clone());
                        }
                    }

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

        match support {
            SupportStatus::Unimplemented(_) => flags.push("Not impl.".to_string()),
            SupportStatus::NotPlanned(_) => flags.push("Not planned".to_string()),
            SupportStatus::Implemented | SupportStatus::Partial(_) => {}
        }

        entry_details.push(EntryDetail {
            line_number: entry.line_number,
            section: entry.section,
            quantity: entry.quantity,
            typed_name: entry.name.clone(),
            card: card_detail_opt,
            interchangeable_key: resolved_oracle_id.as_deref().map(&canonical_oid),
            circled: entry.circled.clone(),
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
            circled: entry.circled.clone(),
            attraction,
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
                // The target already names the line.
                format!(
                    "{} copies of {}. The limit is {} (rule 903.5b).",
                    stats.total_qty, stats.name, limit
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
            && over_limit_oracle_ids.contains(&canonical_oid(oid))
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
                    "{}. The minimum is {}.",
                    card_count(deck_count),
                    deck_rules.min_size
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
                    "{}. The maximum sideboard size is {}.",
                    card_count(sideboard_count),
                    max_sb
                ),
                is_unknown: false,
                unknown_name: None,
                candidates: None,
            });
        }
    }

    // The Attraction deck of a constructed deck (rule 718.2a). Freeform has no deck limits.
    if format != FormatKey::Freeform
        && !attraction_names.is_empty()
        && let Some(message) =
            mtg_core::attractions::attraction_deck_problem(&attraction_names, false)
    {
        problems.push(ValidationProblem {
            target: "Attraction deck".to_string(),
            line_number: None,
            message,
            is_unknown: false,
            unknown_name: None,
            candidates: None,
        });
    }

    // 4. Commander rules (eligibility, count, pair validation, color identity, basic land types)
    let mut illegal_lines = HashSet::new();
    if let Some(cmd_rules) = &deck_rules.commander {
        check_commander_rules(
            format,
            cmd_rules,
            &entry_details,
            commander_count,
            checks.commander_colors,
            &mut problems,
            &mut illegal_lines,
        );
    }

    // 5. Companion rules (rule 702.139)
    check_companion_rules(
        deck_rules,
        &entry_details,
        deck_count,
        &mut problems,
        &mut illegal_lines,
    );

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
    let distinct_with = |wanted: fn(&SupportStatus) -> bool| {
        resolved_entries
            .iter()
            .filter(|e| wanted(&e.support_status))
            .map(|e| e.oracle_id.as_deref().unwrap_or(&e.typed_name))
            .collect::<HashSet<_>>()
            .len() as u32
    };
    let not_planned_distinct = distinct_with(|s| matches!(s, SupportStatus::NotPlanned(_)));
    let not_implemented_distinct =
        distinct_with(|s| !matches!(s, SupportStatus::Implemented | SupportStatus::NotPlanned(_)));

    let totals = ValidationTotals {
        deck_count,
        sideboard_count,
        commander_count,
        unknown_count: distinct_unknown_names.len() as u32,
        illegal_count,
        not_implemented_distinct,
        not_planned_distinct,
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

/// A number of cards with its noun, such as "1 card" or "11 cards".
fn card_count(count: impl std::fmt::Display) -> String {
    let count = count.to_string();
    if count == "1" {
        "1 card".to_string()
    } else {
        format!("{count} cards")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commander_deck::*;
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
    fn attraction_cards_form_their_own_deck() {
        let tmp = tempdir().expect("tempdir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");
        let ride = make_test_card(
            "00000000-0000-0000-0000-000000000020",
            "Synthetic Ride",
            "Artifact - Attraction",
            "Visit - Gain 1 life.",
            None,
            None,
            vec![],
        );
        db.insert_card_json(&ride).expect("insert");
        let parsed = parse_decklist("2 Synthetic Ride");
        let report = validate_deck(&parsed, FormatKey::Modern, Some(&db));
        assert_eq!(report.totals.deck_count, 0);
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.target == "Attraction deck" && p.message.contains("minimum is 10"))
        );

        let freeform = validate_deck(&parsed, FormatKey::Freeform, Some(&db));
        assert_eq!(freeform.totals.deck_count, 0);
        assert!(freeform.entries[0].attraction);
        assert!(freeform.problems.is_empty());
    }

    #[test]
    fn a_deck_of_one_card_says_card() {
        let tmp = tempdir().expect("tempdir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");
        let bear = make_test_card(
            "00000000-0000-0000-0000-000000000030",
            "Synthetic Cub",
            "Creature - Bear",
            "",
            Some("2"),
            Some("2"),
            vec!["G"],
        );
        db.insert_card_json(&bear).expect("insert");
        let one = validate_deck(
            &parse_decklist("1 Synthetic Cub"),
            FormatKey::Modern,
            Some(&db),
        );
        assert!(
            one.problems
                .iter()
                .any(|p| p.target == "Deck" && p.message == "1 card. The minimum is 60.")
        );
        let two = validate_deck(
            &parse_decklist("2 Synthetic Cub"),
            FormatKey::Modern,
            Some(&db),
        );
        assert!(
            two.problems
                .iter()
                .any(|p| p.target == "Deck" && p.message == "2 cards. The minimum is 60.")
        );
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
                "Companion - Your starting deck contains only cards with mana value 4 or greater and land cards."
            ),
            Some(CompanionCondition::MinManaValueAndLands(4))
        );
        assert_eq!(
            parse_companion_condition(
                "Companion - Each permanent card in your starting deck has mana value 1 or less."
            ),
            Some(CompanionCondition::MaxPermanentManaValue(1))
        );
        assert_eq!(
            parse_companion_condition(
                "Companion - Each creature card in your starting deck is a Fox, Moth, or Heron card."
            ),
            Some(CompanionCondition::CreatureTypes(vec![
                "fox".to_string(),
                "moth".to_string(),
                "heron".to_string()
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
                "Companion - Your starting deck contains at least 15 cards more than the minimum deck size."
            ),
            Some(CompanionCondition::ExtraDeckSize(15))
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
            "Lantern Warden",
            "Legendary Creature - Peasant",
            "Choose a Background",
            Some("2"),
            Some("2"),
            vec!["G"],
        );
        let bg_heritage = make_test_card(
            "p-10",
            "Hearth Upbringing",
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

        let companion = serde_json::json!({
            "id": "print-comp-01",
            "oracle_id": "comp-01",
            "name": "Synthetic Lantern Warden",
            "layout": "normal",
            "mana_cost": "{R/G}{R/G}",
            "cmc": 2.0,
            "type_line": "Creature - Lizard Scout",
            "oracle_text": "Companion - Each permanent card in your starting deck has mana value 1 or less.",
            "power": "1",
            "toughness": "4",
            "color_identity": ["R", "G"],
            "legalities": { "commander": "legal", "modern": "legal" }
        });

        let cmc2_creature = serde_json::json!({
            "id": "print-perm-02",
            "oracle_id": "perm-02",
            "name": "Synthetic Bear",
            "layout": "normal",
            "mana_cost": "{G}",
            "cmc": 1.0,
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
            &companion,
            &cmc2_creature,
            &cmc3_creature,
            &plains,
            &unknown_comp,
        ] {
            db.insert_card_json(c).expect("insert");
        }

        // 1. Deck obeying Lantern Warden condition in Modern (all permanents cmc <= 1)
        let legal_modern =
            "Companion\n1 Synthetic Lantern Warden\nDeck\n4 Synthetic Bear\n56 Synthetic Plains";
        let parsed = parse_decklist(legal_modern);
        let report = validate_deck(&parsed, FormatKey::Modern, Some(&db));
        assert!(
            !report
                .problems
                .iter()
                .any(|p| p.message.contains("rule 702.139"))
        );

        // 2. Deck violating Lantern Warden condition in Modern (permanent cmc 3 in deck)
        let illegal_modern = "Companion\n1 Synthetic Lantern Warden\nDeck\n1 Synthetic Elephant\n3 Synthetic Bear\n56 Synthetic Plains";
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
        let multi_comp = "Companion\n1 Synthetic Lantern Warden\n1 Synthetic Nostalgic\nDeck\n60 Synthetic Plains";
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

    #[test]
    fn test_interchangeable_names_in_deck_validation() {
        let tmp = tempdir().expect("tempdir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");

        let alpha_oid = "00000000-0000-0000-0000-000000001001";
        let beta_oid = "00000000-0000-0000-0000-000000001002";
        let banned_a = "00000000-0000-0000-0000-000000001003";
        let banned_b = "00000000-0000-0000-0000-000000001004";
        let restricted_a = "00000000-0000-0000-0000-000000001005";
        let restricted_b = "00000000-0000-0000-0000-000000001006";

        for card in [
            make_test_card(
                alpha_oid,
                "Test Hero Alpha",
                "Legendary Creature - Human Knight",
                "",
                Some("2"),
                Some("2"),
                vec!["W"],
            ),
            serde_json::json!({
                "id": "print-beta",
                "oracle_id": beta_oid,
                "name": "Test Hero Beta",
                "layout": "normal",
                "mana_cost": "{2}",
                "cmc": 2.0,
                "type_line": "Legendary Creature - Human Knight",
                "oracle_text": "",
                "power": "2",
                "toughness": "2",
                "color_identity": ["W"],
                "legalities": {
                    "commander": "legal",
                    "modern": "not_legal"
                },
                "set": "tst",
                "collector_number": "1002",
            }),
            serde_json::json!({
                "id": "print-banned-a",
                "oracle_id": banned_a,
                "name": "Test Banned Alpha",
                "layout": "normal",
                "mana_cost": "{1}",
                "cmc": 1.0,
                "type_line": "Artifact",
                "oracle_text": "",
                "color_identity": [],
                "legalities": { "modern": "banned" },
                "set": "tst",
                "collector_number": "1003",
            }),
            make_test_card(
                banned_b,
                "Test Banned Beta",
                "Artifact",
                "",
                None,
                None,
                vec![],
            ),
            serde_json::json!({
                "id": "print-restricted-a",
                "oracle_id": restricted_a,
                "name": "Test Restricted Alpha",
                "layout": "normal",
                "mana_cost": "{0}",
                "cmc": 0.0,
                "type_line": "Artifact",
                "oracle_text": "",
                "color_identity": [],
                "legalities": { "vintage": "restricted" },
                "set": "tst",
                "collector_number": "1005",
            }),
            serde_json::json!({
                "id": "print-restricted-b",
                "oracle_id": restricted_b,
                "name": "Test Restricted Beta",
                "layout": "normal",
                "mana_cost": "{0}",
                "cmc": 0.0,
                "type_line": "Artifact",
                "oracle_text": "",
                "color_identity": [],
                "legalities": { "vintage": "legal" },
                "set": "tst",
                "collector_number": "1006",
            }),
            make_test_card(
                "00000000-0000-0000-0000-000000001010",
                "Test White Commander",
                "Legendary Creature - Soldier",
                "",
                Some("3"),
                Some("3"),
                vec!["W"],
            ),
            serde_json::json!({
                "id": "print-plains",
                "oracle_id": "00000000-0000-0000-0000-000000001011",
                "name": "Test Plains",
                "layout": "normal",
                "mana_cost": "",
                "cmc": 0.0,
                "type_line": "Basic Land - Plains",
                "oracle_text": "",
                "color_identity": ["W"],
                "legalities": { "commander": "legal", "modern": "legal", "vintage": "legal" },
                "set": "tst",
                "collector_number": "1011",
            }),
            make_test_card(
                "00000000-0000-0000-0000-000000001012",
                "Test Companion",
                "Creature - Otter",
                "Companion - Each nonland card in your starting deck has a different name.",
                Some("3"),
                Some("2"),
                vec!["U"],
            ),
        ] {
            db.insert_card_json(&card).expect("insert");
        }

        let pairs = [
            (alpha_oid, beta_oid),
            (banned_a, banned_b),
            (restricted_a, restricted_b),
        ];
        let checks = DeckChecks {
            interchangeable: &pairs,
            ..Default::default()
        };

        // 1. Copy limit (4-of in Modern): 3 + 2 exceeds 4; 2 + 2 passes, and Beta inherits Modern legality from Alpha.
        let over_four = parse_decklist("3 Test Hero Alpha\n2 Test Hero Beta\n55 Test Plains");
        let rep = validate_deck_with(&over_four, FormatKey::Modern, Some(&db), &checks);
        assert!(
            rep.problems.iter().any(|p| p.message.contains("5 copies")),
            "expected 5-copy problem: {:?}",
            rep.problems
        );
        assert_eq!(rep.totals.illegal_count, 2);

        let exact_four = parse_decklist("2 Test Hero Alpha\n2 Test Hero Beta\n56 Test Plains");
        let rep = validate_deck_with(&exact_four, FormatKey::Modern, Some(&db), &checks);
        assert!(
            rep.problems.is_empty(),
            "expected legal deck: {:?}",
            rep.problems
        );

        // 2. Commander singleton rule (rule 903.5b): 1 Alpha + 1 Beta fails singleton.
        let cmd_dup = parse_decklist(
            "Commander\n1 Test White Commander\nDeck\n1 Test Hero Alpha\n1 Test Hero Beta\n97 Test Plains",
        );
        let rep = validate_deck_with(&cmd_dup, FormatKey::Commander, Some(&db), &checks);
        assert!(
            rep.problems
                .iter()
                .any(|p| p.message.contains("2 copies") && p.message.contains("rule 903.5b")),
            "expected commander singleton problem: {:?}",
            rep.problems
        );

        // 3. Companion singleton check: 1 Alpha + 1 Beta fails singleton-nonland companion.
        let comp_dup = parse_decklist(
            "Companion\n1 Test Companion\nDeck\n1 Test Hero Alpha\n1 Test Hero Beta\n58 Test Plains",
        );
        let rep = validate_deck_with(&comp_dup, FormatKey::Modern, Some(&db), &checks);
        assert!(
            rep.problems
                .iter()
                .any(|p| p.message.contains("fails companion condition")),
            "expected companion singleton problem: {:?}",
            rep.problems
        );

        // 4. Format legality: banned Alpha makes Beta banned in Modern; restricted Alpha limits Alpha + Beta to 1 in Vintage.
        let banned_deck = parse_decklist("1 Test Banned Beta\n59 Test Plains");
        let rep = validate_deck_with(&banned_deck, FormatKey::Modern, Some(&db), &checks);
        assert!(
            rep.problems.iter().any(|p| p.message.contains("banned")),
            "expected banned problem for interchangeable card: {:?}",
            rep.problems
        );

        let restricted_deck =
            parse_decklist("1 Test Restricted Alpha\n1 Test Restricted Beta\n58 Test Plains");
        let rep = validate_deck_with(&restricted_deck, FormatKey::Vintage, Some(&db), &checks);
        assert!(
            rep.problems
                .iter()
                .any(|p| p.message.contains("2 copies") && p.message.contains("limit is 1")),
            "expected restricted limit problem across interchangeable pair: {:?}",
            rep.problems
        );
    }

    #[test]
    fn test_circled_colors_in_commander_color_identity() {
        let tmp = tempdir().expect("tempdir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");

        for card in [
            make_test_card(
                "00000000-0000-0000-0000-000000002001",
                "Test White Commander",
                "Legendary Creature - Knight",
                "",
                Some("3"),
                Some("3"),
                vec!["W"],
            ),
            make_test_card(
                "00000000-0000-0000-0000-000000002002",
                "Test Boros Commander",
                "Legendary Creature - Soldier",
                "",
                Some("3"),
                Some("3"),
                vec!["W", "R"],
            ),
            make_test_card(
                "00000000-0000-0000-0000-000000002003",
                "Test Spires",
                "Land",
                "{T}: Add one mana of either circled color.",
                None,
                None,
                vec![],
            ),
            make_test_card(
                "00000000-0000-0000-0000-000000002004",
                "Test Plains",
                "Basic Land - Plains",
                "{T}: Add {W}.",
                None,
                None,
                vec!["W"],
            ),
        ] {
            db.insert_card_json(&card).expect("insert card");
        }

        // Off-color circled suffix [WB] under mono-white commander fails (rules 207.5, 903.4, 903.5c)
        let bad = parse_decklist(
            "Commander\n1 Test White Commander\nDeck\n1 Test Spires [WB]\n98 Test Plains",
        );
        let rep = validate_deck(&bad, FormatKey::Commander, Some(&db));
        assert!(
            rep.problems
                .iter()
                .any(|p| p.message.contains("Test Spires") && p.message.contains("rule 903.5c")),
            "expected color identity failure for [WB] under mono-W commander: {:?}",
            rep.problems
        );

        // Matching circled suffix [WR] under WR commander is legal (no color identity problem)
        let good = parse_decklist(
            "Commander\n1 Test Boros Commander\nDeck\n1 Test Spires [WR]\n98 Test Plains",
        );
        let rep = validate_deck(&good, FormatKey::Commander, Some(&db));
        assert!(
            rep.problems.is_empty(),
            "expected [WR] under WR commander to be legal: {:?}",
            rep.problems
        );
    }
}

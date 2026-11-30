//! Evaluates parser coverage against cards in the local card database.

use mtg_cards::is_ignored_layout;
use mtg_text::ParseError;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const FORMATS: &[(&str, &str)] = &[
    ("standard", "Standard"),
    ("pioneer", "Pioneer"),
    ("modern", "Modern"),
    ("legacy", "Legacy"),
    ("vintage", "Vintage"),
    ("commander", "Commander"),
    ("brawl", "Brawl"),
    ("pauper", "Pauper"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatCoverage {
    pub key: String,
    pub display_name: String,
    pub legal_cards: usize,
    pub parsed_cards: usize,
    pub supported_cards: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatternGroup {
    pub key: String,
    pub example: String,
    pub count: usize,
    pub sample_cards: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoverageReport {
    pub total_cards: usize,
    pub format_legal_cards: usize,
    pub parsed_cards: usize,
    pub supported_cards: usize,
    pub override_cards: usize,
    pub not_planned_cards: usize,
    pub all_cards_parsed: usize,
    pub all_cards_supported: usize,
    pub format_coverage: Vec<FormatCoverage>,
    pub pattern_groups: Vec<PatternGroup>,
    pub unparsed_spans: HashMap<String, usize>,
    pub parsed_card_names: Vec<String>,
    pub unparsed_card_names: Vec<String>,
    pub sample_cards: Vec<(String, String)>,
}

#[derive(Debug, Default, Clone)]
pub struct CoverageOptions<'a> {
    pub sample: Option<&'a str>,
    pub set: Option<&'a str>,
    pub module: Option<&'a str>,
}

#[derive(Debug, Default, Clone)]
pub struct CoverageCliArgs<'a> {
    pub sample: Option<&'a str>,
    pub db_override: Option<&'a Path>,
    pub set: Option<&'a str>,
    pub json_path: Option<&'a Path>,
    pub compare_path: Option<&'a Path>,
    pub decks: bool,
    pub module: Option<&'a str>,
}

/// Normalizes a clause into a pattern key:
/// - Card name and self-references replaced with `~`
/// - Numbers (digits and number words) replaced with `N`
/// - Mana symbols ({...}) replaced with `{M}`
/// - Quoted names and `named <Name>` neutralized
pub fn pattern_key(clause: &str, card_name: Option<&str>) -> String {
    let mut text = clause.trim().to_string();

    // 1. Replace card name and self-references with ~
    if let Some(name) = card_name {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            text = replace_case_insensitive(&text, trimmed, "~");
            if let Some((first, _)) = trimmed.split_once(',') {
                let first_trimmed = first.trim();
                if first_trimmed.len() >= 3 && !first_trimmed.contains(' ') {
                    text = replace_case_insensitive(&text, first_trimmed, "~");
                }
            }
        }
    }
    for self_phrase in &[
        "this spell",
        "this permanent",
        "this creature",
        "this artifact",
        "this enchantment",
        "this land",
        "this card",
        "this token",
        "this aura",
        "this equipment",
        "this vehicle",
        "this battle",
    ] {
        text = replace_case_insensitive(&text, self_phrase, "~");
    }

    // 2. Neutralize "named <Name>" and "named \"<Name>\"" (card names)
    static NAMED_QUOTED_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"\b(?:named|Named)\s+["“'][^"”']+["”']"#).unwrap()
    });
    text = NAMED_QUOTED_RE
        .replace_all(&text, "named \"NAME\"")
        .to_string();

    static NAMED_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"\b(?:named|Named)\s+[A-Z][A-Za-z0-9'-]+(?:\s+[A-Z][A-Za-z0-9'-]+)*"#)
            .unwrap()
    });
    text = NAMED_RE.replace_all(&text, "named NAME").to_string();

    // 3. Mana symbols: e.g. {W}, {U}, {2}, {T}, {B/G}, etc. -> {M}
    static MANA_RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r#"\{[^}]+\}"#).unwrap());
    text = MANA_RE.replace_all(&text, "{M}").to_string();

    // 4. Numbers as N:
    // First, digit sequences \d+ -> N (e.g. +1/+1 -> +N/+N, 2 -> N)
    static DIGIT_RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r#"\d+"#).unwrap());
    text = DIGIT_RE.replace_all(&text, "N").to_string();

    // Second, written number words
    static WORD_NUM_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r#"(?i)\b(zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty)\b"#,
        )
        .unwrap()
    });
    text = WORD_NUM_RE.replace_all(&text, "N").to_string();

    // 5. Normalize whitespace
    let words: Vec<&str> = text.split_whitespace().collect();
    let joined = words.join(" ");

    // 6. Case-insensitive for the first letter
    lowercase_first_letter(&joined)
}

fn lowercase_first_letter(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut found = false;
    for ch in s.chars() {
        if !found && ch.is_alphabetic() {
            for l in ch.to_lowercase() {
                result.push(l);
            }
            found = true;
        } else {
            result.push(ch);
        }
    }
    result
}

fn replace_case_insensitive(text: &str, target: &str, replacement: &str) -> String {
    let lower_text = text.to_lowercase();
    let lower_target = target.to_lowercase();
    let mut result = String::new();
    let mut last_idx = 0;

    while let Some(pos) = lower_text[last_idx..].find(&lower_target) {
        let abs_pos = last_idx + pos;
        result.push_str(&text[last_idx..abs_pos]);
        result.push_str(replacement);
        last_idx = abs_pos + target.len();
    }
    result.push_str(&text[last_idx..]);
    result
}

/// Identifies the grammar module associated with a failing clause.
pub fn clause_module(clause: &str) -> &'static str {
    let lower = clause.trim().to_lowercase();
    if lower.starts_with("when") || lower.starts_with("whenever") || lower.starts_with("at ") {
        "trigger"
    } else if lower.starts_with("if ") || lower.starts_with("as long as ") {
        "condition"
    } else if lower.starts_with("instead") || lower.contains(" would ") {
        "replacement"
    } else if lower.contains(':') || lower.starts_with('{') || lower.starts_with("pay ") {
        "cost"
    } else if lower.starts_with("as ~")
        || lower.starts_with("~ enters")
        || lower.contains("get +")
        || lower.contains("gets +")
        || lower.contains("have ")
        || lower.contains("has ")
    {
        "static_ability"
    } else {
        "effect"
    }
}

#[allow(dead_code)]
pub fn evaluate_coverage(
    conn: &Connection,
    sample: Option<&str>,
) -> anyhow::Result<CoverageReport> {
    evaluate_coverage_with_options(
        conn,
        &CoverageOptions {
            sample,
            set: None,
            module: None,
        },
    )
}

pub fn evaluate_coverage_with_options(
    conn: &Connection,
    options: &CoverageOptions,
) -> anyhow::Result<CoverageReport> {
    // Learn the subtype words from every type line, as the card database does when it opens.
    {
        let mut types = conn.prepare("SELECT DISTINCT type_line FROM cards")?;
        for type_line in types.query_map([], |row| row.get::<_, String>(0))? {
            mtg_text::registry::register_type_line(&type_line?);
        }
    }

    // If set code is provided, query cards first printed in that set
    let mut set_oracle_ids: Option<HashSet<String>> = None;
    if let Some(set_code) = options.set {
        let has_printings: bool = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='printings'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0)
            > 0;
        if has_printings {
            let mut set_stmt = conn.prepare(
                "SELECT p.oracle_id FROM printings p \
                 JOIN (SELECT oracle_id, MIN(released_at) as min_rel FROM printings GROUP BY oracle_id) f \
                 ON p.oracle_id = f.oracle_id AND p.released_at = f.min_rel \
                 WHERE LOWER(p.set_code) = LOWER(?1)",
            )?;
            let ids: HashSet<String> = set_stmt
                .query_map([set_code], |row| row.get::<_, String>(0))?
                .filter_map(|r| r.ok())
                .collect();
            set_oracle_ids = Some(ids);
        } else {
            set_oracle_ids = Some(HashSet::new());
        }
    }

    let mut stmt = conn.prepare(
        "SELECT oracle_id, name, layout, mana_cost, type_line, oracle_text, power, toughness, loyalty, defense, legalities \
         FROM cards WHERE type_line NOT IN ('Card // Card', 'Card', 'Stickers')",
    )?;

    let mut total_cards = 0usize;
    let mut format_legal_cards = 0usize;
    let mut parsed_cards = 0usize;
    let mut supported_cards = 0usize;
    let mut override_cards = 0usize;
    let mut not_planned_cards = 0usize;
    let mut all_cards_parsed = 0usize;
    let mut all_cards_supported = 0usize;

    let mut parsed_card_names = Vec::new();
    let mut unparsed_card_names = Vec::new();
    let mut pattern_map: HashMap<String, PatternGroup> = HashMap::new();
    let mut sample_cards = Vec::new();

    let mut format_stats: Vec<(&'static str, &'static str, usize, usize, usize)> = FORMATS
        .iter()
        .map(|(key, name)| (*key, *name, 0usize, 0usize, 0usize))
        .collect();

    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, Option<String>>(6)?,
            row.get::<_, Option<String>>(7)?,
            row.get::<_, Option<String>>(8)?,
            row.get::<_, Option<String>>(9)?,
            row.get::<_, String>(10)?,
        ))
    })?;

    for row in rows {
        let (
            oracle_id,
            name,
            layout,
            mana_cost,
            type_line,
            oracle_text,
            power,
            toughness,
            loyalty,
            defense,
            legalities_raw,
        ) = row?;

        if is_ignored_layout(&layout) {
            continue;
        }

        if let Some(ref allowed_ids) = set_oracle_ids
            && !allowed_ids.contains(&oracle_id)
        {
            continue;
        }

        total_cards += 1;

        let legalities: HashMap<String, String> =
            serde_json::from_str(&legalities_raw).unwrap_or_default();

        let is_format_legal = FORMATS.iter().any(|(key, _)| {
            matches!(
                legalities.get(*key).map(|s| s.as_str()),
                Some("legal" | "restricted")
            )
        });

        let cost_ref = if mana_cost.is_empty() {
            None
        } else {
            Some(mana_cost.as_str())
        };
        let text_ref = oracle_text.as_deref().filter(|s| !s.is_empty());
        let p_ref = power.as_deref().filter(|s| !s.is_empty());
        let t_ref = toughness.as_deref().filter(|s| !s.is_empty());
        let l_ref = loyalty.as_deref().filter(|s| !s.is_empty());
        let d_ref = defense.as_deref().filter(|s| !s.is_empty());

        let (is_parsed, is_supported) = match mtg_text::parse_card(
            &name, cost_ref, &type_line, text_ref, p_ref, t_ref, l_ref, d_ref,
        ) {
            Ok(face) => {
                let supported = mtg_core::support::engine_supports(&face).is_ok();
                (true, supported)
            }
            Err(ParseError::Unparsed(span)) => {
                let trimmed = span.trim().to_string();
                let key = pattern_key(&trimmed, Some(&name));
                let matches_sample = options.sample == Some(trimmed.as_str())
                    || options.sample == Some(key.as_str());
                if matches_sample && sample_cards.len() < 5 {
                    sample_cards.push((name.clone(), oracle_text.clone().unwrap_or_default()));
                }
                if is_format_legal && !key.is_empty() {
                    let entry = pattern_map
                        .entry(key.clone())
                        .or_insert_with(|| PatternGroup {
                            key: key.clone(),
                            example: trimmed.clone(),
                            count: 0,
                            sample_cards: Vec::new(),
                        });
                    entry.count += 1;
                    if entry.sample_cards.len() < 5 && !entry.sample_cards.contains(&name) {
                        entry.sample_cards.push(name.clone());
                    }
                }
                (false, false)
            }
            Err(e) => {
                let msg = format!("{e}");
                let key = pattern_key(&msg, Some(&name));
                if is_format_legal && !key.is_empty() {
                    let entry = pattern_map
                        .entry(key.clone())
                        .or_insert_with(|| PatternGroup {
                            key: key.clone(),
                            example: msg.clone(),
                            count: 0,
                            sample_cards: Vec::new(),
                        });
                    entry.count += 1;
                    if entry.sample_cards.len() < 5 && !entry.sample_cards.contains(&name) {
                        entry.sample_cards.push(name.clone());
                    }
                }
                (false, false)
            }
        };

        if is_parsed {
            all_cards_parsed += 1;
        }
        if is_supported {
            all_cards_supported += 1;
        }
        if mtg_cards::has_override(&oracle_id) {
            override_cards += 1;
        }

        if is_format_legal {
            format_legal_cards += 1;
            if is_parsed {
                parsed_cards += 1;
                parsed_card_names.push(name.clone());
            } else {
                unparsed_card_names.push(name.clone());
            }
            if is_supported {
                supported_cards += 1;
            }
        } else {
            not_planned_cards += 1;
        }

        for (key, _, legal_count, p_count, sup_count) in &mut format_stats {
            if matches!(
                legalities.get(*key).map(|s| s.as_str()),
                Some("legal" | "restricted")
            ) {
                *legal_count += 1;
                if is_parsed {
                    *p_count += 1;
                }
                if is_supported {
                    *sup_count += 1;
                }
            }
        }
    }

    let format_coverage = format_stats
        .into_iter()
        .map(
            |(key, name, legal_cards, parsed_cards, supported_cards)| FormatCoverage {
                key: key.to_string(),
                display_name: name.to_string(),
                legal_cards,
                parsed_cards,
                supported_cards,
            },
        )
        .collect();

    let mut pattern_groups: Vec<PatternGroup> = pattern_map.into_values().collect();

    // Filter by module if requested
    if let Some(target_module) = options.module {
        pattern_groups.retain(|g| {
            clause_module(&g.example) == target_module || clause_module(&g.key) == target_module
        });
    }

    pattern_groups.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));

    let unparsed_spans: HashMap<String, usize> = pattern_groups
        .iter()
        .map(|g| (g.key.clone(), g.count))
        .collect();

    Ok(CoverageReport {
        total_cards,
        format_legal_cards,
        parsed_cards,
        supported_cards,
        override_cards,
        not_planned_cards,
        all_cards_parsed,
        all_cards_supported,
        format_coverage,
        pattern_groups,
        unparsed_spans,
        parsed_card_names,
        unparsed_card_names,
        sample_cards,
    })
}

pub fn print_coverage_report(report: &CoverageReport) {
    for (name, text) in &report.sample_cards {
        println!("--- {name}\n{text}\n");
    }

    let percentage = if report.format_legal_cards > 0 {
        (report.parsed_cards as f64 / report.format_legal_cards as f64) * 100.0
    } else {
        0.0
    };
    let supported_percentage = if report.format_legal_cards > 0 {
        (report.supported_cards as f64 / report.format_legal_cards as f64) * 100.0
    } else {
        0.0
    };

    println!("=== MTGSim Parser Coverage Report ===");
    println!(
        "Format-legal cards evaluated: {} (all cards in database: {})",
        report.format_legal_cards, report.total_cards
    );
    println!(
        "Fully parsed cards:           {} ({percentage:.2}%) [all cards: {}]",
        report.parsed_cards, report.all_cards_parsed
    );
    println!(
        "Engine supported cards:       {} ({supported_percentage:.2}%) [all cards: {}]",
        report.supported_cards, report.all_cards_supported
    );
    println!("Cards using override:         {}", report.override_cards);
    println!("Not planned (no format):      {}", report.not_planned_cards);
    println!(
        "Unparsed format-legal cards:  {}",
        report
            .format_legal_cards
            .saturating_sub(report.parsed_cards)
    );
    println!();
    println!("=== Coverage by Format ===");
    println!(
        "{:<12} {:>11} {:>13} {:>9} {:>16} {:>9}",
        "Format", "Legal Cards", "Parsed Cards", "Parsed %", "Engine Supported", "Engine %"
    );
    for fc in &report.format_coverage {
        let pct = if fc.legal_cards > 0 {
            (fc.parsed_cards as f64 / fc.legal_cards as f64) * 100.0
        } else {
            0.0
        };
        let sup_pct = if fc.legal_cards > 0 {
            (fc.supported_cards as f64 / fc.legal_cards as f64) * 100.0
        } else {
            0.0
        };
        println!(
            "{:<12} {:>11} {:>13} {:>8.2}% {:>16} {:>8.2}%",
            fc.display_name, fc.legal_cards, fc.parsed_cards, pct, fc.supported_cards, sup_pct
        );
    }
    println!();
    println!("=== 30 Most Common Unparsed Patterns ===");
    for (rank, group) in report.pattern_groups.iter().take(30).enumerate() {
        println!(
            "{:2}. [{:5} cards] {} (e.g. \"{}\")",
            rank + 1,
            group.count,
            group.key,
            group.example
        );
    }
}

pub fn run_decks_coverage(repo_root: &Path, db_path: &Path) -> anyhow::Result<()> {
    let decks_dir = repo_root.join("data").join("decks");
    if !decks_dir.exists() {
        anyhow::bail!("Decks directory not found at {}", decks_dir.display());
    }

    let db = mtg_cards::CardDatabase::open(db_path)?;
    println!("=== Inspecting Decks in data/decks/ ===\n");

    let mut total_decks = 0;
    let mut total_flagged_cards = 0;

    let mut deck_files: Vec<_> = std::fs::read_dir(&decks_dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "txt"))
        .collect();
    deck_files.sort_by_key(|e| e.path());

    for entry in deck_files {
        let path = entry.path();
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let json_path = decks_dir.join(format!("{stem}.json"));
        let (deck_name, format) = if json_path.exists() {
            if let Ok(content) = std::fs::read_to_string(&json_path) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                    let name = val
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&stem)
                        .to_string();
                    let fmt_str = val
                        .get("format")
                        .and_then(|v| v.as_str())
                        .unwrap_or("freeform");
                    let fmt = match fmt_str.to_lowercase().as_str() {
                        "standard" => mtg_cards::FormatKey::Standard,
                        "pioneer" => mtg_cards::FormatKey::Pioneer,
                        "modern" => mtg_cards::FormatKey::Modern,
                        "legacy" => mtg_cards::FormatKey::Legacy,
                        "vintage" => mtg_cards::FormatKey::Vintage,
                        "commander" => mtg_cards::FormatKey::Commander,
                        "brawl" => mtg_cards::FormatKey::Standard,
                        "pauper" => mtg_cards::FormatKey::Pauper,
                        _ => mtg_cards::FormatKey::Freeform,
                    };
                    (name, fmt)
                } else {
                    (stem.to_string(), mtg_cards::FormatKey::Freeform)
                }
            } else {
                (stem.to_string(), mtg_cards::FormatKey::Freeform)
            }
        } else {
            (stem.to_string(), mtg_cards::FormatKey::Freeform)
        };

        let text = std::fs::read_to_string(&path)?;
        let decklist = mtg_cards::parse_decklist(&text);
        let report = mtg_cards::validate_deck(&decklist, format, Some(&db));

        // Group entries by distinct resolved name / typed name
        let mut distinct_cards: HashMap<String, (Vec<String>, String)> = HashMap::new();
        for deck_entry in &report.entries {
            let card_name = deck_entry
                .resolved_name
                .clone()
                .unwrap_or_else(|| deck_entry.typed_name.clone());
            let distinct = distinct_cards
                .entry(card_name)
                .or_insert_with(|| (Vec::new(), String::new()));
            for flag in &deck_entry.flags {
                if !distinct.0.contains(flag) {
                    distinct.0.push(flag.clone());
                }
            }
            if distinct.1.is_empty() {
                distinct.1 = match &deck_entry.support_status {
                    mtg_cards::SupportStatus::Unimplemented(r) => r.clone(),
                    mtg_cards::SupportStatus::Partial(r) => r.clone(),
                    mtg_cards::SupportStatus::Implemented => {
                        if !deck_entry.flags.is_empty() {
                            deck_entry.flags.join(", ")
                        } else {
                            String::new()
                        }
                    }
                };
            }
        }

        let total_distinct = distinct_cards.len();
        let mut flagged: Vec<_> = distinct_cards
            .into_iter()
            .filter(|(_, (flags, _))| !flags.is_empty())
            .collect();
        flagged.sort_by(|a, b| a.0.cmp(&b.0));
        let flagged_count = flagged.len();

        println!("Deck: {} ({}) [{}]", deck_name, format.display_name(), stem);
        println!(
            "  Distinct cards: {}, Flagged: {}",
            total_distinct, flagged_count
        );
        for (card_name, (flags, reason)) in &flagged {
            println!("    - {} [{}]: {}", card_name, flags.join(", "), reason);
        }
        println!();

        total_decks += 1;
        total_flagged_cards += flagged_count;
    }

    println!("Total decks evaluated: {}", total_decks);
    println!(
        "Total flagged cards across all decks: {}",
        total_flagged_cards
    );
    Ok(())
}

pub fn run_compare(report: &CoverageReport, compare_path: &Path) -> anyhow::Result<()> {
    if !compare_path.exists() {
        anyhow::bail!("Baseline JSON file not found at {}", compare_path.display());
    }

    let content = std::fs::read_to_string(compare_path)?;
    let baseline: CoverageReport = serde_json::from_str(&content).map_err(|e| {
        anyhow::anyhow!(
            "Failed to parse baseline JSON at {}: {e}",
            compare_path.display()
        )
    })?;

    let curr_pct = if report.format_legal_cards > 0 {
        (report.parsed_cards as f64 / report.format_legal_cards as f64) * 100.0
    } else {
        0.0
    };
    let base_pct = if baseline.format_legal_cards > 0 {
        (baseline.parsed_cards as f64 / baseline.format_legal_cards as f64) * 100.0
    } else {
        0.0
    };
    let pct_delta = curr_pct - base_pct;
    let count_delta = (report.parsed_cards as i64) - (baseline.parsed_cards as i64);

    let base_parsed_set: HashSet<&str> = baseline
        .parsed_card_names
        .iter()
        .map(|s| s.as_str())
        .collect();
    let curr_parsed_set: HashSet<&str> = report
        .parsed_card_names
        .iter()
        .map(|s| s.as_str())
        .collect();

    let mut newly_parsed: Vec<&str> = curr_parsed_set
        .iter()
        .filter(|name| !base_parsed_set.contains(*name))
        .copied()
        .collect();
    newly_parsed.sort_unstable();

    let mut newly_unparsed: Vec<&str> = base_parsed_set
        .iter()
        .filter(|name| !curr_parsed_set.contains(*name))
        .copied()
        .collect();
    newly_unparsed.sort_unstable();

    println!("=== MTGSim Parser Coverage Comparison ===");
    println!("Baseline file: {}", compare_path.display());
    println!(
        "Baseline: {:.2}% ({}/{} format-legal cards)",
        base_pct, baseline.parsed_cards, baseline.format_legal_cards
    );
    println!(
        "Current:  {:.2}% ({}/{} format-legal cards)",
        curr_pct, report.parsed_cards, report.format_legal_cards
    );
    println!("Delta:    {:+.2}% ({:+} cards)\n", pct_delta, count_delta);

    println!("Newly parsed cards ({}):", newly_parsed.len());
    if newly_parsed.is_empty() {
        println!("  (none)");
    } else {
        for name in newly_parsed.iter().take(20) {
            println!("  + {name}");
        }
        if newly_parsed.len() > 20 {
            println!("  ... and {} more", newly_parsed.len() - 20);
        }
    }
    println!();

    println!(
        "Newly unparsed cards / regressions ({}):",
        newly_unparsed.len()
    );
    if newly_unparsed.is_empty() {
        println!("  (none)");
    } else {
        for name in newly_unparsed.iter().take(20) {
            println!("  - {name}");
        }
        if newly_unparsed.len() > 20 {
            println!("  ... and {} more", newly_unparsed.len() - 20);
        }
    }

    Ok(())
}

pub fn run_parse_coverage(repo_root: &Path, args: CoverageCliArgs) -> anyhow::Result<()> {
    let db_path = args
        .db_override
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| repo_root.join(".cache").join("cards.sqlite"));
    if !db_path.exists() {
        anyhow::bail!(
            "Card database not found at {}. Run `cargo xtask cards-update` first.",
            db_path.display()
        );
    }

    if args.decks {
        return run_decks_coverage(repo_root, &db_path);
    }

    let conn = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let options = CoverageOptions {
        sample: args.sample,
        set: args.set,
        module: args.module,
    };
    let report = evaluate_coverage_with_options(&conn, &options)?;

    if let Some(compare_path) = args.compare_path {
        run_compare(&report, compare_path)?;
    } else {
        print_coverage_report(&report);
    }

    if let Some(json_path) = args.json_path {
        let dest = if json_path.parent().is_none() || json_path.parent() == Some(Path::new("")) {
            repo_root.join(".cache").join("coverage").join(json_path)
        } else {
            json_path.to_path_buf()
        };
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&report)?;
        std::fs::write(&dest, json)?;
        println!("\nCoverage report written to {}", dest.display());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pattern_key_replaces_card_name_and_self() {
        let key = pattern_key(
            "Whenever Synthetic Bear attacks, this creature deals 2 damage.",
            Some("Synthetic Bear"),
        );
        assert_eq!(key, "whenever ~ attacks, ~ deals N damage.");

        let legend_key = pattern_key(
            "Whenever Norin, the Synthetic attacks, Norin deals 3 damage.",
            Some("Norin, the Synthetic"),
        );
        assert_eq!(legend_key, "whenever ~ attacks, ~ deals N damage.");
    }

    #[test]
    fn test_pattern_key_numbers_and_mana() {
        let key = pattern_key(
            "Pay {2}{U}, {T}: target creature gets +3/+3 until end of turn and you gain two life.",
            None,
        );
        assert_eq!(
            key,
            "pay {M}{M}, {M}: target creature gets +N/+N until end of turn and you gain N life."
        );
    }

    #[test]
    fn test_pattern_key_neutralizes_names() {
        let key = pattern_key(
            "Create a 1/1 green Saproling creature token named Voja and choose a card named \"Synthetic Lotus\".",
            None,
        );
        assert_eq!(
            key,
            "create a N/N green Saproling creature token named NAME and choose a card named \"NAME\"."
        );
    }

    #[test]
    fn test_grouping_merges_different_numbers_and_names() {
        let clause1 = "Whenever Synthetic Drake attacks, it deals 2 damage to any target.";
        let clause2 = "Whenever Synthetic Griffin attacks, it deals 5 damage to any target.";

        let key1 = pattern_key(clause1, Some("Synthetic Drake"));
        let key2 = pattern_key(clause2, Some("Synthetic Griffin"));

        assert_eq!(key1, key2);
        assert_eq!(key1, "whenever ~ attacks, it deals N damage to any target.");
    }

    #[test]
    fn test_pattern_key_case_insensitive_first_letter() {
        assert_eq!(pattern_key("Scry 2.", None), pattern_key("scry 1.", None));
        assert_eq!(pattern_key("Scry 2.", None), "scry N.");
        assert_eq!(
            pattern_key("Look at the top two cards", None),
            pattern_key("look at the top four cards", None)
        );
        assert_eq!(
            pattern_key("Look at the top two cards", None),
            "look at the top N cards"
        );
    }

    #[test]
    fn test_pattern_key_preserves_quoted_non_names() {
        assert_eq!(
            pattern_key("Pump without \"until end of turn\"", None),
            "pump without \"until end of turn\""
        );
        assert_eq!(
            pattern_key("\"multicolored\" not supported", None),
            "\"multicolored\" not supported"
        );
        assert_eq!(
            pattern_key("keyword filter: \"creature with flying\"", None),
            "keyword filter: \"creature with flying\""
        );
    }

    #[test]
    fn test_coverage_per_format_in_memory() {
        let conn = Connection::open_in_memory().expect("open in memory db");
        conn.execute_batch(
            "CREATE TABLE cards (
                oracle_id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                layout TEXT NOT NULL,
                mana_cost TEXT NOT NULL,
                cmc REAL NOT NULL,
                type_line TEXT NOT NULL,
                oracle_text TEXT NOT NULL,
                colors TEXT NOT NULL,
                color_identity TEXT NOT NULL,
                keywords TEXT NOT NULL,
                legalities TEXT NOT NULL,
                power TEXT,
                toughness TEXT,
                loyalty TEXT,
                defense TEXT,
                default_printing_id TEXT NOT NULL
            );",
        )
        .expect("create table");

        // Synthetic cards (strictly adhering to content policy)
        conn.execute(
            "INSERT INTO cards (oracle_id, name, layout, mana_cost, cmc, type_line, oracle_text, colors, color_identity, keywords, legalities, power, toughness, loyalty, defense, default_printing_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            rusqlite::params![
                "card-1",
                "Synthetic Bear",
                "normal",
                "{1}{G}",
                2.0,
                "Creature - Bear",
                "",
                "[\"G\"]",
                "[\"G\"]",
                "[]",
                r#"{"standard":"legal","pioneer":"legal","modern":"legal","legacy":"legal","vintage":"legal","commander":"legal","brawl":"legal","pauper":"legal"}"#,
                "2",
                "2",
                Option::<String>::None,
                Option::<String>::None,
                "print-1",
            ],
        )
        .expect("insert card 1");

        conn.execute(
            "INSERT INTO cards (oracle_id, name, layout, mana_cost, cmc, type_line, oracle_text, colors, color_identity, keywords, legalities, power, toughness, loyalty, defense, default_printing_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            rusqlite::params![
                "card-2",
                "Synthetic Mox",
                "normal",
                "{0}",
                0.0,
                "Artifact",
                "",
                "[]",
                "[]",
                "[]",
                r#"{"vintage":"restricted","commander":"banned"}"#,
                Option::<String>::None,
                Option::<String>::None,
                Option::<String>::None,
                Option::<String>::None,
                "print-2",
            ],
        )
        .expect("insert card 2");

        conn.execute(
            "INSERT INTO cards (oracle_id, name, layout, mana_cost, cmc, type_line, oracle_text, colors, color_identity, keywords, legalities, power, toughness, loyalty, defense, default_printing_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            rusqlite::params![
                "00000000-0000-0000-0000-000000000001",
                "Synthetic Complex",
                "normal",
                "{U}",
                1.0,
                "Instant",
                "Perform unparseable synthetic action.",
                "[\"U\"]",
                "[\"U\"]",
                "[]",
                r#"{"modern":"legal","legacy":"legal","vintage":"legal","commander":"legal"}"#,
                Option::<String>::None,
                Option::<String>::None,
                Option::<String>::None,
                Option::<String>::None,
                "print-3",
            ],
        )
        .expect("insert card 3");

        // Ignored layout (should be skipped)
        conn.execute(
            "INSERT INTO cards (oracle_id, name, layout, mana_cost, cmc, type_line, oracle_text, colors, color_identity, keywords, legalities, power, toughness, loyalty, defense, default_printing_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            rusqlite::params![
                "card-4",
                "Synthetic Scheme",
                "scheme",
                "",
                0.0,
                "Scheme",
                "",
                "[]",
                "[]",
                "[]",
                r#"{"vintage":"not_legal"}"#,
                Option::<String>::None,
                Option::<String>::None,
                Option::<String>::None,
                Option::<String>::None,
                "print-4",
            ],
        )
        .expect("insert card 4");

        // Card not legal in any format ("not planned")
        conn.execute(
            "INSERT INTO cards (oracle_id, name, layout, mana_cost, cmc, type_line, oracle_text, colors, color_identity, keywords, legalities, power, toughness, loyalty, defense, default_printing_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            rusqlite::params![
                "card-5",
                "Synthetic Unplanned",
                "normal",
                "{3}",
                3.0,
                "Artifact",
                "",
                "[]",
                "[]",
                "[]",
                r#"{"standard":"not_legal","modern":"not_legal"}"#,
                Option::<String>::None,
                Option::<String>::None,
                Option::<String>::None,
                Option::<String>::None,
                "print-5",
            ],
        )
        .expect("insert card 5");

        let report = evaluate_coverage(&conn, None).expect("evaluate");
        assert_eq!(report.total_cards, 4);
        assert_eq!(report.format_legal_cards, 3);
        assert_eq!(report.not_planned_cards, 1);
        assert_eq!(report.parsed_cards, 2);
        assert_eq!(report.override_cards, 1);

        let by_key: HashMap<String, &FormatCoverage> = report
            .format_coverage
            .iter()
            .map(|fc| (fc.key.clone(), fc))
            .collect();

        assert_eq!(by_key["standard"].legal_cards, 1);
        assert_eq!(by_key["standard"].parsed_cards, 1);

        assert_eq!(by_key["brawl"].legal_cards, 1);
        assert_eq!(by_key["brawl"].parsed_cards, 1);

        assert_eq!(by_key["pioneer"].legal_cards, 1);
        assert_eq!(by_key["pioneer"].parsed_cards, 1);

        assert_eq!(by_key["modern"].legal_cards, 2);
        assert_eq!(by_key["modern"].parsed_cards, 1);

        assert_eq!(by_key["legacy"].legal_cards, 2);
        assert_eq!(by_key["legacy"].parsed_cards, 1);

        // Vintage includes restricted cards! (Synthetic Mox is restricted)
        assert_eq!(by_key["vintage"].legal_cards, 3);
        assert_eq!(by_key["vintage"].parsed_cards, 2);

        assert_eq!(by_key["commander"].legal_cards, 2);
        assert_eq!(by_key["commander"].parsed_cards, 1);

        assert_eq!(by_key["pauper"].legal_cards, 1);
        assert_eq!(by_key["pauper"].parsed_cards, 1);
    }
}

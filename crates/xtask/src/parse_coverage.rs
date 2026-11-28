//! Evaluates parser coverage against all cards in the local card database.

use mtg_cards::is_ignored_layout;
use mtg_text::ParseError;
use rusqlite::{Connection, OpenFlags};
use std::collections::HashMap;
use std::path::Path;

pub const FORMATS: &[(&str, &str)] = &[
    ("standard", "Standard"),
    ("pioneer", "Pioneer"),
    ("modern", "Modern"),
    ("legacy", "Legacy"),
    ("vintage", "Vintage"),
    ("commander", "Commander"),
    ("pauper", "Pauper"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatCoverage {
    pub key: String,
    pub display_name: String,
    pub legal_cards: usize,
    pub parsed_cards: usize,
    pub supported_cards: usize,
}

#[derive(Debug, Clone)]
pub struct CoverageReport {
    pub total_cards: usize,
    pub parsed_cards: usize,
    pub supported_cards: usize,
    pub override_cards: usize,
    pub format_coverage: Vec<FormatCoverage>,
    pub unparsed_spans: HashMap<String, usize>,
    pub sample_cards: Vec<(String, String)>,
}

pub fn evaluate_coverage(
    conn: &Connection,
    sample: Option<&str>,
) -> anyhow::Result<CoverageReport> {
    // Learn the subtype words from every type line, as the card database does when it opens.
    {
        let mut types = conn.prepare("SELECT DISTINCT type_line FROM cards")?;
        for type_line in types.query_map([], |row| row.get::<_, String>(0))? {
            mtg_text::registry::register_type_line(&type_line?);
        }
    }

    let mut stmt = conn.prepare(
        "SELECT oracle_id, name, layout, mana_cost, type_line, oracle_text, power, toughness, loyalty, defense, legalities \
         FROM cards WHERE type_line NOT IN ('Card // Card', 'Card', 'Stickers')",
    )?;

    let mut total_cards = 0usize;
    let mut parsed_cards = 0usize;
    let mut supported_cards = 0usize;
    let mut override_cards = 0usize;
    let mut unparsed_spans: HashMap<String, usize> = HashMap::new();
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

        total_cards += 1;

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
                parsed_cards += 1;
                let supported = mtg_core::support::engine_supports(&face).is_ok();
                if supported {
                    supported_cards += 1;
                }
                (true, supported)
            }
            Err(ParseError::Unparsed(span)) => {
                let trimmed = span.trim().to_string();
                if sample == Some(trimmed.as_str()) && sample_cards.len() < 5 {
                    sample_cards.push((name.clone(), oracle_text.clone().unwrap_or_default()));
                }
                if !trimmed.is_empty() {
                    *unparsed_spans.entry(trimmed).or_insert(0) += 1;
                }
                if mtg_cards::has_override(&oracle_id) {
                    override_cards += 1;
                }
                (false, false)
            }
            Err(e) => {
                let msg = format!("{e}");
                *unparsed_spans.entry(msg).or_insert(0) += 1;
                if mtg_cards::has_override(&oracle_id) {
                    override_cards += 1;
                }
                (false, false)
            }
        };

        let legalities: HashMap<String, String> =
            serde_json::from_str(&legalities_raw).unwrap_or_default();

        for (key, _, legal_count, parsed_count, supported_count) in &mut format_stats {
            if matches!(
                legalities.get(*key).map(|s| s.as_str()),
                Some("legal" | "restricted")
            ) {
                *legal_count += 1;
                if is_parsed {
                    *parsed_count += 1;
                }
                if is_supported {
                    *supported_count += 1;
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

    Ok(CoverageReport {
        total_cards,
        parsed_cards,
        supported_cards,
        override_cards,
        format_coverage,
        unparsed_spans,
        sample_cards,
    })
}

pub fn print_coverage_report(report: &CoverageReport) {
    for (name, text) in &report.sample_cards {
        println!("--- {name}\n{text}\n");
    }

    let percentage = if report.total_cards > 0 {
        (report.parsed_cards as f64 / report.total_cards as f64) * 100.0
    } else {
        0.0
    };

    println!("=== MTGSim Parser Coverage Report ===");
    println!("Total cards evaluated: {}", report.total_cards);
    println!(
        "Fully parsed cards:    {} ({percentage:.2}%)",
        report.parsed_cards
    );
    let supported_percentage = if report.total_cards > 0 {
        (report.supported_cards as f64 / report.total_cards as f64) * 100.0
    } else {
        0.0
    };
    println!(
        "Engine supported cards: {} ({supported_percentage:.2}%)",
        report.supported_cards
    );
    println!("Cards using override:  {}", report.override_cards);
    println!(
        "Unparsed cards:        {}",
        report.total_cards - report.parsed_cards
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
    println!("=== 30 Most Common Unparsed Spans ===");

    let mut span_vec: Vec<_> = report
        .unparsed_spans
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    span_vec.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    for (rank, (span, count)) in span_vec.into_iter().take(30).enumerate() {
        println!("{:2}. [{:5} cards] {}", rank + 1, count, span);
    }
}

pub fn run_parse_coverage(
    repo_root: &Path,
    sample: Option<&str>,
    db_override: Option<&Path>,
) -> anyhow::Result<()> {
    let db_path = db_override
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| repo_root.join(".cache").join("cards.sqlite"));
    if !db_path.exists() {
        anyhow::bail!(
            "Card database not found at {}. Run `cargo xtask cards-update` first.",
            db_path.display()
        );
    }

    let conn = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let report = evaluate_coverage(&conn, sample)?;
    print_coverage_report(&report);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
                r#"{"standard":"legal","pioneer":"legal","modern":"legal","legacy":"legal","vintage":"legal","commander":"legal","pauper":"legal"}"#,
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

        // Placeholder row (should be filtered out by query)
        conn.execute(
            "INSERT INTO cards (oracle_id, name, layout, mana_cost, cmc, type_line, oracle_text, colors, color_identity, keywords, legalities, power, toughness, loyalty, defense, default_printing_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            rusqlite::params![
                "card-5",
                "Placeholder",
                "normal",
                "",
                0.0,
                "Card // Card",
                "",
                "[]",
                "[]",
                "[]",
                "{}",
                Option::<String>::None,
                Option::<String>::None,
                Option::<String>::None,
                Option::<String>::None,
                "print-5",
            ],
        )
        .expect("insert card 5");

        let report = evaluate_coverage(&conn, None).expect("evaluate");
        assert_eq!(report.total_cards, 3);
        assert_eq!(report.parsed_cards, 2);
        assert_eq!(report.override_cards, 1);

        let by_key: HashMap<String, &FormatCoverage> = report
            .format_coverage
            .iter()
            .map(|fc| (fc.key.clone(), fc))
            .collect();

        assert_eq!(by_key["standard"].legal_cards, 1);
        assert_eq!(by_key["standard"].parsed_cards, 1);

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

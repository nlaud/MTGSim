//! Audits every card the parser marks supported: renders its IR back into canonical text and
//! compares it with the normalized Oracle text, clause by clause. The report goes to the
//! terminal only.

use mtg_cards::is_ignored_layout;
use mtg_text::audit::{Mismatch, MismatchKind, audit_face, render_face};
use rusqlite::{Connection, OpenFlags};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// One audited face that the parser accepted and that has mismatches.
struct Finding {
    card: String,
    mismatches: Vec<Mismatch>,
}

/// The totals and findings of one audit run.
pub struct AuditReport {
    pub faces: usize,
    pub supported: usize,
    pub engine_supported: usize,
    findings: Vec<Finding>,
}

impl AuditReport {
    pub fn mismatched_faces(&self) -> usize {
        self.findings.len()
    }
}

/// The patterns of a mismatch: one per missing or extra word.
fn patterns(m: &Mismatch) -> Vec<String> {
    let kind = match m.kind {
        MismatchKind::Missing => "missing",
        MismatchKind::Extra => "extra",
    };
    let mut seen = BTreeSet::new();
    m.words
        .iter()
        .filter(|w| seen.insert((*w).clone()))
        .map(|w| format!("{kind} `{w}`"))
        .collect()
}

struct FaceRow {
    name: String,
    mana_cost: String,
    type_line: String,
    oracle_text: String,
    power: Option<String>,
    toughness: Option<String>,
    loyalty: Option<String>,
    defense: Option<String>,
}

fn load_faces(conn: &Connection) -> anyhow::Result<Vec<FaceRow>> {
    let mut stmt = conn.prepare(
        "SELECT f.name, f.mana_cost, f.type_line, f.oracle_text, f.power, f.toughness, f.loyalty, f.defense, \
         c.layout \
         FROM faces f JOIN cards c ON c.oracle_id = f.oracle_id \
         WHERE f.type_line NOT IN ('Card // Card', 'Card', 'Stickers') \
         ORDER BY f.name, f.face_index",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            FaceRow {
                name: row.get(0)?,
                mana_cost: row.get(1)?,
                type_line: row.get(2)?,
                oracle_text: row.get(3)?,
                power: row.get(4)?,
                toughness: row.get(5)?,
                loyalty: row.get(6)?,
                defense: row.get(7)?,
            },
            row.get::<_, String>(8)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (face, layout) = row?;
        if !is_ignored_layout(&layout) {
            out.push(face);
        }
    }
    Ok(out)
}

fn parse_face(f: &FaceRow) -> Result<mtg_ir::CardFace, mtg_text::ParseError> {
    mtg_text::parse_single_face(
        &f.name,
        Some(f.mana_cost.as_str()).filter(|s| !s.is_empty()),
        &f.type_line,
        Some(f.oracle_text.as_str()).filter(|s| !s.is_empty()),
        f.power.as_deref().filter(|s| !s.is_empty()),
        f.toughness.as_deref().filter(|s| !s.is_empty()),
        f.loyalty.as_deref(),
        f.defense.as_deref(),
    )
}

fn register_subtypes(conn: &Connection) -> anyhow::Result<()> {
    let mut types = conn.prepare("SELECT DISTINCT type_line FROM faces")?;
    for type_line in types.query_map([], |row| row.get::<_, String>(0))? {
        mtg_text::registry::register_type_line(&type_line?);
    }
    Ok(())
}

/// Runs the audit over every face in the database.
pub fn evaluate_audit(conn: &Connection) -> anyhow::Result<AuditReport> {
    register_subtypes(conn)?;
    let faces = load_faces(conn)?;
    let mut report = AuditReport {
        faces: faces.len(),
        supported: 0,
        engine_supported: 0,
        findings: Vec::new(),
    };
    for f in &faces {
        let Ok(face) = parse_face(f) else {
            continue;
        };
        report.supported += 1;
        if mtg_core::support::engine_supports(&face).is_ok() {
            report.engine_supported += 1;
        }
        let text = Some(f.oracle_text.as_str()).filter(|s| !s.is_empty());
        let mismatches = audit_face(&f.name, text, &face);
        if !mismatches.is_empty() {
            report.findings.push(Finding {
                card: f.name.clone(),
                mismatches,
            });
        }
    }
    Ok(report)
}

fn print_report(report: &AuditReport, sample: Option<&str>) {
    println!("=== MTGSim Parse Audit ===");
    println!("Faces evaluated:            {}", report.faces);
    println!("Faces the parser supports:  {}", report.supported);
    println!("Faces the engine supports:  {}", report.engine_supported);
    println!(
        "Supported faces with a clause the IR does not cover: {}",
        report.mismatched_faces()
    );

    let mut by_pattern: BTreeMap<String, Vec<(&str, &Mismatch)>> = BTreeMap::new();
    for finding in &report.findings {
        for m in &finding.mismatches {
            for p in patterns(m) {
                by_pattern.entry(p).or_default().push((&finding.card, m));
            }
        }
    }
    let mut ranked: Vec<_> = by_pattern.iter().collect();
    ranked.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(b.0)));

    if let Some(pattern) = sample {
        println!();
        println!("=== Samples for patterns containing {pattern:?} ===");
        for (key, list) in ranked.iter().filter(|(k, _)| k.contains(pattern)) {
            println!("{key} ({} clauses)", list.len());
            for (card, m) in list.iter().take(8) {
                println!("  {card}: {} -> {}", m.clause, m.words.join(" "));
            }
        }
        return;
    }

    println!();
    println!("=== 40 Most Common Mismatch Patterns ===");
    for (rank, (key, list)) in ranked.iter().take(40).enumerate() {
        let mut cards: Vec<&str> = list.iter().map(|(c, _)| *c).collect();
        cards.dedup();
        let examples: Vec<&str> = cards.into_iter().take(3).collect();
        println!(
            "{:2}. [{:5} clauses] {key}  e.g. {}",
            rank + 1,
            list.len(),
            examples.join("; ")
        );
    }
}

fn print_card(conn: &Connection, name: &str) -> anyhow::Result<()> {
    for f in load_faces(conn)?.iter().filter(|f| f.name == name) {
        println!("--- {}\n{}\n", f.name, f.oracle_text);
        match parse_face(f) {
            Ok(face) => {
                println!("Rendered IR:");
                for line in render_face(&face) {
                    println!("  {line}");
                }
                let text = Some(f.oracle_text.as_str()).filter(|s| !s.is_empty());
                for m in audit_face(&f.name, text, &face) {
                    println!(
                        "MISMATCH {:?}: {} -> {}",
                        m.kind,
                        m.clause,
                        m.words.join(" ")
                    );
                }
                println!("{}", serde_json::to_string_pretty(&face)?);
            }
            Err(e) => println!("Unsupported: {e}"),
        }
    }
    Ok(())
}

pub fn run_parse_audit(
    repo_root: &Path,
    db_override: Option<&Path>,
    sample: Option<&str>,
    card: Option<&str>,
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
    if let Some(name) = card {
        register_subtypes(&conn)?;
        return print_card(&conn, name);
    }
    let report = evaluate_audit(&conn)?;
    print_report(&report, sample);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_name_each_distinct_word_once() {
        let m = Mismatch {
            kind: MismatchKind::Missing,
            clause: "Draw a card unless you pay".to_string(),
            words: vec!["unless".into(), "pay".into(), "pay".into()],
        };
        assert_eq!(patterns(&m), vec!["missing `unless`", "missing `pay`"]);
    }

    #[test]
    fn audit_of_an_invented_database_flags_only_dropped_clauses() {
        let conn = Connection::open_in_memory().expect("memory db");
        conn.execute_batch(
            "CREATE TABLE cards (oracle_id TEXT, layout TEXT);
             CREATE TABLE faces (oracle_id TEXT, face_index INTEGER, name TEXT, mana_cost TEXT,
                type_line TEXT, oracle_text TEXT, power TEXT, toughness TEXT,
                loyalty TEXT, defense TEXT);
             INSERT INTO cards VALUES ('a', 'normal');
             INSERT INTO faces VALUES ('a', 0, 'Test Bolt', '{R}', 'Instant',
                '~ deals 2 damage to any target.', NULL, NULL, NULL, NULL);",
        )
        .expect("schema");
        let report = evaluate_audit(&conn).expect("audit");
        assert_eq!(report.faces, 1);
        assert_eq!(report.supported, 1);
        assert_eq!(report.mismatched_faces(), 0);
    }
}

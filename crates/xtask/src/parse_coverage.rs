//! Evaluates parser coverage against all cards in the local card database.

use mtg_cards::is_ignored_layout;
use mtg_text::ParseError;
use rusqlite::{Connection, OpenFlags};
use std::collections::HashMap;
use std::path::Path;

pub fn run_parse_coverage(repo_root: &Path, sample: Option<&str>) -> anyhow::Result<()> {
    let db_path = repo_root.join(".cache").join("cards.sqlite");
    if !db_path.exists() {
        anyhow::bail!(
            "Card database not found at {}. Run `cargo xtask cards-update` first.",
            db_path.display()
        );
    }

    let conn = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;

    // Learn the subtype words from every type line, as the card database does when it opens.
    {
        let mut types = conn.prepare("SELECT DISTINCT type_line FROM cards")?;
        for type_line in types.query_map([], |row| row.get::<_, String>(0))? {
            mtg_text::registry::register_type_line(&type_line?);
        }
    }

    let mut stmt = conn.prepare(
        "SELECT name, layout, mana_cost, type_line, oracle_text, power, toughness, loyalty, defense \
         FROM cards WHERE type_line NOT IN ('Card // Card', 'Card', 'Stickers')",
    )?;

    let mut total_cards = 0usize;
    let mut parsed_cards = 0usize;
    let mut shown = 0usize;
    let mut unparsed_spans: HashMap<String, usize> = HashMap::new();

    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, Option<String>>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, Option<String>>(6)?,
            row.get::<_, Option<String>>(7)?,
            row.get::<_, Option<String>>(8)?,
        ))
    })?;

    for row in rows {
        let (name, layout, mana_cost, type_line, oracle_text, power, toughness, loyalty, defense) =
            row?;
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

        match mtg_text::parse_card(
            &name, cost_ref, &type_line, text_ref, p_ref, t_ref, l_ref, d_ref,
        ) {
            Ok(_) => {
                parsed_cards += 1;
            }
            Err(ParseError::Unparsed(span)) => {
                let trimmed = span.trim().to_string();
                if sample == Some(trimmed.as_str()) && shown < 5 {
                    shown += 1;
                    println!(
                        "--- {name}
{}
",
                        oracle_text.as_deref().unwrap_or("")
                    );
                }
                if !trimmed.is_empty() {
                    *unparsed_spans.entry(trimmed).or_insert(0) += 1;
                }
            }
            Err(e) => {
                let msg = format!("{e}");
                *unparsed_spans.entry(msg).or_insert(0) += 1;
            }
        }
    }

    let percentage = if total_cards > 0 {
        (parsed_cards as f64 / total_cards as f64) * 100.0
    } else {
        0.0
    };

    println!("=== MTGSim Parser Coverage Report ===");
    println!("Total cards evaluated: {total_cards}");
    println!("Fully parsed cards:    {parsed_cards} ({percentage:.2}%)");
    println!("Unparsed cards:        {}", total_cards - parsed_cards);
    println!();
    println!("=== 30 Most Common Unparsed Spans ===");

    let mut span_vec: Vec<_> = unparsed_spans.into_iter().collect();
    span_vec.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    for (rank, (span, count)) in span_vec.into_iter().take(30).enumerate() {
        println!("{:2}. [{:5} cards] {}", rank + 1, count, span);
    }

    Ok(())
}

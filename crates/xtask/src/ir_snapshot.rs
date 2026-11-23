//! IR snapshot generation and verification against local card database.

use mtg_cards::CardDatabase;
use mtg_cards::compute_ir_snapshot;
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::path::Path;

/// Runs the IR snapshot command.
///
/// If `update` is true, recomputes the IR snapshot from the card database and writes
/// it to `<repo_root>/snapshots/ir_snapshot.json`.
/// If `update` is false, recomputes the snapshot and verifies it matches the committed file,
/// failing if any difference is found.
pub fn run_ir_snapshot(
    repo_root: &Path,
    db_path: Option<&Path>,
    update: bool,
) -> anyhow::Result<()> {
    let resolved_db = match db_path {
        Some(p) => p.to_path_buf(),
        None => repo_root.join(".cache/cards.sqlite"),
    };

    if !resolved_db.exists() {
        anyhow::bail!(
            "Card database not found at {}. Run 'cargo xtask cards-update' first.",
            resolved_db.display()
        );
    }

    println!("Opening database at {}", resolved_db.display());
    let db = CardDatabase::open(&resolved_db)?;
    let conn =
        Connection::open_with_flags(&resolved_db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;

    let current = compute_ir_snapshot(&conn, &db)?;
    let snapshot_file = repo_root.join("snapshots").join("ir_snapshot.json");

    if update {
        if let Some(parent) = snapshot_file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let serialized = serde_json::to_string_pretty(&current)?;
        std::fs::write(&snapshot_file, serialized)?;
        println!(
            "Updated IR snapshot at {} ({} cards).",
            snapshot_file.display(),
            current.len()
        );
        Ok(())
    } else {
        if !snapshot_file.exists() {
            anyhow::bail!(
                "Committed IR snapshot not found at {}. Run with --update to generate it.",
                snapshot_file.display()
            );
        }

        let contents = std::fs::read_to_string(&snapshot_file)?;
        let committed: BTreeMap<String, Vec<mtg_ir::CardFace>> = serde_json::from_str(&contents)
            .map_err(|e| {
                anyhow::anyhow!(
                    "Failed to parse committed IR snapshot {}: {e}",
                    snapshot_file.display()
                )
            })?;

        if current == committed {
            println!(
                "IR snapshot matches local card data: {} cards verified.",
                current.len()
            );
            Ok(())
        } else {
            let mut added = Vec::new();
            let mut removed = Vec::new();
            let mut changed = Vec::new();

            for (k, v) in &current {
                match committed.get(k) {
                    None => added.push(k.as_str()),
                    Some(c_v) if c_v != v => changed.push(k.as_str()),
                    _ => {}
                }
            }
            for k in committed.keys() {
                if !current.contains_key(k) {
                    removed.push(k.as_str());
                }
            }

            eprintln!("IR snapshot mismatch detected!");
            eprintln!("  Added cards:   {}", added.len());
            eprintln!("  Removed cards: {}", removed.len());
            eprintln!("  Changed cards: {}", changed.len());

            if !added.is_empty() {
                eprintln!(
                    "  Sample added oracle IDs:   {:?}",
                    &added[..added.len().min(5)]
                );
            }
            if !removed.is_empty() {
                eprintln!(
                    "  Sample removed oracle IDs: {:?}",
                    &removed[..removed.len().min(5)]
                );
            }
            if !changed.is_empty() {
                eprintln!(
                    "  Sample changed oracle IDs: {:?}",
                    &changed[..changed.len().min(5)]
                );
            }

            anyhow::bail!(
                "IR snapshot differs from database. Run 'cargo xtask ir-snapshot --update' to refresh after an intended change."
            );
        }
    }
}

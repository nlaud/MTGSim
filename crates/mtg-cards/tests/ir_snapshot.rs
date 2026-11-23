//! Snapshot test for Oracle text to IR that reads card data from the local cache
//! and verifies against committed snapshots/ir_snapshot.json.

use mtg_cards::{CardDatabase, compute_ir_snapshot};
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[test]
#[ignore = "requires real Scryfall cache in .cache/cards.sqlite"]
fn test_ir_snapshot_matches_local_cache() {
    let repo_root = if Path::new(".cache/cards.sqlite").exists() {
        PathBuf::from(".")
    } else if Path::new("../../.cache/cards.sqlite").exists() {
        PathBuf::from("../..")
    } else {
        panic!(
            "Real card database not found in .cache/cards.sqlite; run cargo xtask cards-update first."
        );
    };

    let db_path = repo_root.join(".cache/cards.sqlite");
    let snapshot_file = repo_root.join("snapshots/ir_snapshot.json");

    assert!(
        snapshot_file.exists(),
        "Committed snapshot file missing at {}; run 'cargo xtask ir-snapshot --update'",
        snapshot_file.display()
    );

    let db = CardDatabase::open(&db_path).expect("Failed to open card database");
    let conn = Connection::open_with_flags(&db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .expect("Failed to open read-only connection");

    let current = compute_ir_snapshot(&conn, &db).expect("Failed to compute IR snapshot");

    let contents = std::fs::read_to_string(&snapshot_file).expect("Failed to read snapshot file");
    let committed: BTreeMap<String, Vec<mtg_ir::CardFace>> =
        serde_json::from_str(&contents).expect("Failed to parse committed snapshot JSON");

    assert_eq!(
        current.len(),
        committed.len(),
        "Card count mismatch between current database and committed snapshot"
    );

    assert_eq!(
        current, committed,
        "IR snapshot mismatch! Run 'cargo xtask ir-snapshot --update' to refresh after an intended change."
    );
}

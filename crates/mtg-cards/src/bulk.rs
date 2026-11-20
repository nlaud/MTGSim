//! Scryfall bulk data downloader and streaming importer.

use crate::db::{CardDatabase, SCHEMA_VERSION};
use crate::scryfall::{BulkDataItem, DownloadProgress, ScryfallClient, UpdatePhase};
use flate2::read::GzDecoder;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BulkImportSummary {
    pub cards: usize,
    pub printings: usize,
    pub rulings: usize,
    pub files_downloaded: usize,
    pub elapsed_millis: u64,
}

pub struct BulkImporter<'a> {
    client: &'a ScryfallClient,
    db: &'a CardDatabase,
    cache_dir: PathBuf,
}

impl<'a> BulkImporter<'a> {
    pub fn new(client: &'a ScryfallClient, db: &'a CardDatabase, cache_dir: &Path) -> Self {
        Self {
            client,
            db,
            cache_dir: cache_dir.to_path_buf(),
        }
    }

    pub fn bulk_dir(&self) -> PathBuf {
        self.cache_dir.join("bulk")
    }

    /// Runs the check and update process:
    /// 1. Fetches metadata from /bulk-data.
    /// 2. Compares updated_at with values in SQLite meta table.
    /// 3. Downloads changed files to .cache/bulk/ atomically.
    /// 4. If files changed or DB empty/outdated, streams into SQLite in a single transaction.
    pub fn update<F>(&self, on_progress: F) -> Result<BulkImportSummary, String>
    where
        F: Fn(DownloadProgress),
    {
        let start_time = Instant::now();
        let bulk_dir = self.bulk_dir();
        std::fs::create_dir_all(&bulk_dir)
            .map_err(|e| format!("Failed to create bulk cache dir: {e}"))?;

        // 1. Get bulk metadata
        let bulk_items = self
            .client
            .get_bulk_data()
            .map_err(|e| format!("Failed to fetch bulk data list: {e}"))?;

        let mut oracle_item: Option<BulkDataItem> = None;
        let mut default_item: Option<BulkDataItem> = None;
        let mut rulings_item: Option<BulkDataItem> = None;

        for item in bulk_items {
            match item.r#type.as_str() {
                "oracle_cards" => oracle_item = Some(item),
                "default_cards" => default_item = Some(item),
                "rulings" => rulings_item = Some(item),
                _ => {}
            }
        }

        let oracle_item = oracle_item
            .ok_or_else(|| "Missing 'oracle_cards' in Scryfall bulk data".to_string())?;
        let default_item = default_item
            .ok_or_else(|| "Missing 'default_cards' in Scryfall bulk data".to_string())?;
        let rulings_item =
            rulings_item.ok_or_else(|| "Missing 'rulings' in Scryfall bulk data".to_string())?;

        let stored_oracle_update = self
            .db
            .get_meta("updated_at:oracle_cards")
            .map_err(|e| e.to_string())?;
        let stored_default_update = self
            .db
            .get_meta("updated_at:default_cards")
            .map_err(|e| e.to_string())?;
        let stored_rulings_update = self
            .db
            .get_meta("updated_at:rulings")
            .map_err(|e| e.to_string())?;
        let schema_ver = self
            .db
            .get_schema_version()
            .map_err(|e| e.to_string())?
            .unwrap_or(0);

        let oracle_file = bulk_dir.join("oracle_cards.jsonl.gz");
        let default_file = bulk_dir.join("default_cards.jsonl.gz");
        let rulings_file = bulk_dir.join("rulings.jsonl.gz");

        let need_oracle = stored_oracle_update.as_deref() != Some(&oracle_item.updated_at)
            || !oracle_file.exists();
        let need_default = stored_default_update.as_deref() != Some(&default_item.updated_at)
            || !default_file.exists();
        let need_rulings = stored_rulings_update.as_deref() != Some(&rulings_item.updated_at)
            || !rulings_file.exists();

        let need_db_rebuild = need_oracle
            || need_default
            || need_rulings
            || schema_ver != SCHEMA_VERSION
            || self.db.is_empty().unwrap_or(true);

        let mut files_downloaded = 0;
        let mut download_queue = Vec::new();
        if need_oracle {
            download_queue.push((&oracle_item, &oracle_file));
        }
        if need_default {
            download_queue.push((&default_item, &default_file));
        }
        if need_rulings {
            download_queue.push((&rulings_item, &rulings_file));
        }

        let total_downloads = download_queue.len();
        for (idx, (item, dest)) in download_queue.into_iter().enumerate() {
            self.client
                .download_file(
                    &item.jsonl_download_uri,
                    dest,
                    idx + 1,
                    total_downloads,
                    &on_progress,
                )
                .map_err(|e| format!("Failed downloading {}: {e}", item.r#type))?;
            files_downloaded += 1;
        }

        let now_str = chrono_like_now();

        if need_db_rebuild {
            on_progress(DownloadProgress {
                phase: UpdatePhase::Importing,
                bytes_done: 0,
                bytes_total: None,
                file_index: total_downloads,
                file_count: total_downloads,
            });
            // Rebuild database from bulk files in a single transaction
            self.import_files_into_db(
                &oracle_file,
                &default_file,
                &rulings_file,
                &oracle_item.updated_at,
                &default_item.updated_at,
                &rulings_item.updated_at,
                &now_str,
            )?;
        } else {
            // Just update last check time
            self.db
                .set_meta("last_check_time", &now_str)
                .map_err(|e| e.to_string())?;
        }

        let cards_count = self.db.card_count().map_err(|e| e.to_string())?;
        let printings_count: i64 = {
            let conn = self.db.conn.lock().unwrap();
            conn.query_row("SELECT count(*) FROM printings", [], |r| r.get::<_, i64>(0))
                .unwrap_or(0)
        };
        let rulings_count: i64 = {
            let conn = self.db.conn.lock().unwrap();
            conn.query_row("SELECT count(*) FROM rulings", [], |r| r.get::<_, i64>(0))
                .unwrap_or(0)
        };

        Ok(BulkImportSummary {
            cards: cards_count,
            printings: printings_count as usize,
            rulings: rulings_count as usize,
            files_downloaded,
            elapsed_millis: start_time.elapsed().as_millis() as u64,
        })
    }

    /// Returns true when the database holds card data from an older import version and the bulk
    /// files to rebuild it are in the cache.
    pub fn needs_local_rebuild(&self) -> bool {
        let bulk_dir = self.bulk_dir();
        let files_present = ["oracle_cards", "default_cards", "rulings"]
            .iter()
            .all(|kind| bulk_dir.join(format!("{kind}.jsonl.gz")).exists());
        let old_schema = self.db.get_schema_version().ok().flatten() != Some(SCHEMA_VERSION);
        files_present && old_schema && !self.db.is_empty().unwrap_or(true)
    }

    /// Rebuilds the database from the bulk files in the cache, with no network.
    /// The stored `updated_at` values stay, so the next update still downloads only changed files.
    pub fn rebuild_from_local(&self) -> Result<(), String> {
        let bulk_dir = self.bulk_dir();
        let oracle_file = bulk_dir.join("oracle_cards.jsonl.gz");
        let default_file = bulk_dir.join("default_cards.jsonl.gz");
        let rulings_file = bulk_dir.join("rulings.jsonl.gz");

        if !oracle_file.exists() || !default_file.exists() || !rulings_file.exists() {
            return Err(
                "Cannot rebuild from local bulk files: one or more files are missing".to_string(),
            );
        }

        let meta = |key: &str| self.db.get_meta(key).ok().flatten().unwrap_or_default();
        let last_check = self
            .db
            .get_meta("last_check_time")
            .ok()
            .flatten()
            .unwrap_or_else(chrono_like_now);
        self.import_files_into_db(
            &oracle_file,
            &default_file,
            &rulings_file,
            &meta("updated_at:oracle_cards"),
            &meta("updated_at:default_cards"),
            &meta("updated_at:rulings"),
            &last_check,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn import_files_into_db(
        &self,
        oracle_path: &Path,
        default_path: &Path,
        rulings_path: &Path,
        oracle_updated: &str,
        default_updated: &str,
        rulings_updated: &str,
        check_time: &str,
    ) -> Result<(), String> {
        let mut conn = self.db.conn.lock().unwrap();
        let tx = conn
            .transaction()
            .map_err(|e| format!("Failed to begin database transaction: {e}"))?;

        // Clear existing card data for a clean rebuild
        tx.execute_batch(
            "DELETE FROM cards;
             DELETE FROM faces;
             DELETE FROM printings;
             DELETE FROM names;
             DELETE FROM token_parts;
             DELETE FROM rulings;",
        )
        .map_err(|e| format!("Failed to clear tables: {e}"))?;

        // 1. Stream oracle_cards.jsonl.gz
        {
            let file = File::open(oracle_path)
                .map_err(|e| format!("Failed to open oracle_cards file: {e}"))?;
            let decoder = GzDecoder::new(file);
            let reader = BufReader::with_capacity(128 * 1024, decoder);

            for line in reader.lines() {
                let line_str = line.map_err(|e| format!("Error reading oracle line: {e}"))?;
                if line_str.trim().is_empty() {
                    continue;
                }
                let val: serde_json::Value = serde_json::from_str(&line_str)
                    .map_err(|e| format!("Invalid JSON in oracle line: {e}"))?;

                crate::db::insert_card(&tx, &val)
                    .map_err(|e| format!("Failed to insert oracle card: {e}"))?;
                crate::db::insert_printing(&tx, &val)
                    .map_err(|e| format!("Failed to insert oracle card printing: {e}"))?;
            }
        }

        // 2. Stream default_cards.jsonl.gz for printings
        {
            let file = File::open(default_path)
                .map_err(|e| format!("Failed to open default_cards file: {e}"))?;
            let decoder = GzDecoder::new(file);
            let reader = BufReader::with_capacity(128 * 1024, decoder);

            for line in reader.lines() {
                let line_str =
                    line.map_err(|e| format!("Error reading default cards line: {e}"))?;
                if line_str.trim().is_empty() {
                    continue;
                }
                let val: serde_json::Value = serde_json::from_str(&line_str)
                    .map_err(|e| format!("Invalid JSON in default cards line: {e}"))?;

                // Printings only: the card data comes from oracle_cards alone.
                crate::db::insert_printing(&tx, &val)
                    .map_err(|e| format!("Failed to insert printing from default cards: {e}"))?;
            }
        }

        // 3. Stream rulings.jsonl.gz
        {
            let file = File::open(rulings_path)
                .map_err(|e| format!("Failed to open rulings file: {e}"))?;
            let decoder = GzDecoder::new(file);
            let reader = BufReader::with_capacity(128 * 1024, decoder);

            let mut stmt = tx
                .prepare(
                    "INSERT INTO rulings (oracle_id, published_at, source, comment)
                     VALUES (?1, ?2, ?3, ?4)",
                )
                .map_err(|e| format!("Failed to prepare rulings statement: {e}"))?;

            for line in reader.lines() {
                let line_str = line.map_err(|e| format!("Error reading ruling line: {e}"))?;
                if line_str.trim().is_empty() {
                    continue;
                }
                let val: serde_json::Value = serde_json::from_str(&line_str)
                    .map_err(|e| format!("Invalid JSON in ruling line: {e}"))?;

                let oid = match val.get("oracle_id").and_then(|v| v.as_str()) {
                    Some(s) => s,
                    None => continue,
                };
                let pub_at = val
                    .get("published_at")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let src = val.get("source").and_then(|v| v.as_str()).unwrap_or("wotc");
                let comment = val.get("comment").and_then(|v| v.as_str()).unwrap_or("");

                stmt.execute(params![oid, pub_at, src, comment])
                    .map_err(|e| format!("Failed to insert ruling: {e}"))?;
            }
        }

        // 4. Update meta table
        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('schema_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![SCHEMA_VERSION.to_string()],
        )
        .map_err(|e: rusqlite::Error| e.to_string())?;

        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('updated_at:oracle_cards', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![oracle_updated],
        )
        .map_err(|e: rusqlite::Error| e.to_string())?;

        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('updated_at:default_cards', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![default_updated],
        )
        .map_err(|e: rusqlite::Error| e.to_string())?;

        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('updated_at:rulings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![rulings_updated],
        )
        .map_err(|e: rusqlite::Error| e.to_string())?;

        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('last_check_time', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![check_time],
        )
        .map_err(|e: rusqlite::Error| e.to_string())?;

        tx.commit()
            .map_err(|e| format!("Failed to commit import transaction: {e}"))?;
        // An import rewrites every table, so it leaves a log as big as the database behind.
        CardDatabase::checkpoint_on(&conn);

        Ok(())
    }
}

fn chrono_like_now() -> String {
    let now = std::time::SystemTime::now();
    let duration = now
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = duration.as_secs();

    // Basic ISO 8601 formatting without extra external crate
    let days = secs / 86400;
    let rem_secs = secs % 86400;
    let hours = rem_secs / 3600;
    let mins = (rem_secs % 3600) / 60;
    let s = rem_secs % 60;

    // Unix epoch day calculation (1970-01-01)
    let (year, month, day) = days_to_ymd(days as i64);

    format!("{year:04}-{month:02}-{day:02}T{hours:02}:{mins:02}:{s:02}Z")
}

fn days_to_ymd(days: i64) -> (i64, u8, u8) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = (mp as i32 + if mp < 10 { 3 } else { -9 }) as u8;
    let y = y + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

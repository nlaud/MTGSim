//! SQLite card database storage, schema management, and queries.

use crate::names::{fold_name, is_ignored_layout};
use crate::support::SupportStatus;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// The version of the database layout and of how the import fills it. A change rebuilds the
/// database from the bulk files in the cache.
pub const SCHEMA_VERSION: i32 = 4;

/// A fingerprint of the Oracle text parser and the IR, computed by the build script from their
/// source. Any change to either one gives a new value, so cached parses are never stale.
pub const PARSER_VERSION: i64 = match i64::from_str_radix(env!("MTG_PARSER_FINGERPRINT"), 10) {
    Ok(v) => v,
    Err(_) => panic!("MTG_PARSER_FINGERPRINT must be an integer"),
};

/// Computes the SHA-256 hex digest of oracle text.
pub fn hash_oracle_text(text: &str) -> String {
    use std::fmt::Write;
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    let result = hasher.finalize();
    let mut s = String::with_capacity(64);
    for byte in result {
        let _ = write!(s, "{:02x}", byte);
    }
    s
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CardFaceRecord {
    pub face_index: u32,
    pub name: String,
    pub mana_cost: String,
    pub type_line: String,
    pub oracle_text: String,
    pub power: Option<String>,
    pub toughness: Option<String>,
    pub loyalty: Option<String>,
    pub defense: Option<String>,
}

pub type CardFace = CardFaceRecord;

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CardNameSearchResult {
    pub name: String,
    pub oracle_id: String,
    pub type_line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CardRuling {
    pub published_at: String,
    pub source: String,
    pub comment: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CardDetail {
    pub oracle_id: String,
    pub name: String,
    pub layout: String,
    pub mana_cost: String,
    pub cmc: f64,
    pub type_line: String,
    pub oracle_text: String,
    pub colors: Vec<String>,
    pub color_identity: Vec<String>,
    pub keywords: Vec<String>,
    pub legalities: HashMap<String, String>,
    pub power: Option<String>,
    pub toughness: Option<String>,
    pub loyalty: Option<String>,
    pub defense: Option<String>,
    pub default_printing_id: String,
    pub faces: Vec<CardFaceRecord>,
    pub rulings: Vec<CardRuling>,
}

pub const SUPPORTED_FORMATS: &[&str] = &[
    "standard",
    "pioneer",
    "modern",
    "legacy",
    "vintage",
    "commander",
    "brawl",
    "pauper",
];

pub fn is_card_format_legal(legalities: &HashMap<String, String>) -> bool {
    SUPPORTED_FORMATS.iter().any(|&fmt| {
        matches!(
            legalities.get(fmt).map(|s| s.as_str()),
            Some("legal" | "restricted")
        )
    })
}

pub fn readable_parse_error(err: &mtg_text::ParseError) -> String {
    match err {
        mtg_text::ParseError::Unparsed(clause) => {
            format!("The clause '{clause}' is not understood yet.")
        }
        mtg_text::ParseError::UnsupportedMana(mana) => {
            format!("The mana symbol '{mana}' is not supported yet.")
        }
        mtg_text::ParseError::InvalidPowerToughness(pt) => {
            format!("The power and toughness '{pt}' are not supported yet.")
        }
        mtg_text::ParseError::InvalidTypeLine(tl) => {
            format!("The type line '{tl}' is not supported yet.")
        }
    }
}

pub fn readable_engine_error(err: &mtg_core::support::Unsupported) -> String {
    format!("The engine does not support '{}' yet.", err.node)
}

fn parse_pt_str(s: Option<&str>) -> Option<i32> {
    match s {
        Some(s) if !s.trim().is_empty() => {
            if s.trim() == "*" {
                Some(0)
            } else {
                s.trim().parse::<i32>().ok()
            }
        }
        _ => None,
    }
}

fn parse_cost_str(s: &str) -> Option<mtg_ir::mana::ManaCost> {
    if s.trim().is_empty() {
        None
    } else {
        mtg_text::parse_mana_cost(s).ok().flatten()
    }
}

fn parse_types_str(
    s: &str,
) -> (
    Vec<mtg_ir::card_type::CardType>,
    Vec<mtg_ir::card_type::SuperType>,
    Vec<String>,
) {
    if let Ok(parsed) = mtg_text::parse_type_line(s) {
        (parsed.card_types, parsed.supertypes, parsed.subtypes)
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    }
}

pub fn inert_face_from_detail(detail: &CardDetail) -> mtg_ir::CardFace {
    let (card_types, supertypes, subtypes) = parse_types_str(&detail.type_line);
    let mana_cost = parse_cost_str(&detail.mana_cost);
    let power = parse_pt_str(detail.power.as_deref());
    let toughness = parse_pt_str(detail.toughness.as_deref());
    let loyalty = parse_pt_str(detail.loyalty.as_deref());
    let defense = parse_pt_str(detail.defense.as_deref());
    mtg_ir::CardFace::inert_typed(
        &detail.name,
        mana_cost,
        card_types,
        supertypes,
        subtypes,
        power,
        toughness,
        loyalty,
        defense,
    )
}

pub fn inert_face_from_record(f: &CardFaceRecord) -> mtg_ir::CardFace {
    let (card_types, supertypes, subtypes) = parse_types_str(&f.type_line);
    let mana_cost = parse_cost_str(&f.mana_cost);
    let power = parse_pt_str(f.power.as_deref());
    let toughness = parse_pt_str(f.toughness.as_deref());
    let loyalty = parse_pt_str(f.loyalty.as_deref());
    let defense = parse_pt_str(f.defense.as_deref());
    mtg_ir::CardFace::inert_typed(
        &f.name, mana_cost, card_types, supertypes, subtypes, power, toughness, loyalty, defense,
    )
}

/// What the effects of a card name outside the card itself.
#[derive(Default)]
struct RelatedCards {
    meld_into: std::collections::BTreeSet<String>,
    /// The dungeon types the card ventures into, or none for a plain venture.
    dungeon_types: std::collections::BTreeSet<Option<String>>,
}

impl RelatedCards {
    /// Walks a serialized card face, so an effect is found however deep it is nested.
    fn collect(&mut self, value: &serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, inner) in map {
                    let text = |field: &str| inner.get(field).and_then(|v| v.as_str());
                    match key.as_str() {
                        "meld" => {
                            self.meld_into.extend(text("into").map(str::to_string));
                        }
                        "ventureInto" => {
                            self.dungeon_types
                                .extend(text("subtype").map(|s| Some(s.to_string())));
                        }
                        "takeInitiative" => {
                            self.dungeon_types
                                .insert(Some(mtg_ir::card_type::UNDERCITY.to_string()));
                        }
                        _ => {}
                    }
                    self.collect(inner);
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|i| self.collect(i)),
            // `Effect::Venture` has no fields, so it is a plain string.
            serde_json::Value::String(text) if text == "venture" => {
                self.dungeon_types.insert(None);
            }
            _ => {}
        }
    }
}

/// A dungeon card for casual play that is not one of the dungeons a venture normally offers. A
/// deck can still list it.
const CASUAL_DUNGEON: &str = "06b9590d-01bf-4fae-9837-352c9e04267a";

#[derive(Clone)]
pub struct CardDatabase {
    pub(crate) path: PathBuf,
    /// The connection for writes, such as an import, which can hold it for a minute or more.
    pub(crate) conn: Arc<Mutex<Connection>>,
    /// A read-only connection for queries. In WAL mode it reads the last committed data while
    /// a write runs, so a status, card or image request never waits for an import.
    reader: Arc<Mutex<Connection>>,
}

/// Finds a printing by set code and collector number in any letter case. The
/// `idx_printings_set_num_folded` index serves it, so it never scans every printing.
pub(crate) const SET_NUMBER_QUERY: &str = "SELECT oracle_id, printing_id FROM printings
     WHERE lower(set_code) = ?1 AND lower(collector_number) = ?2 LIMIT 1";

/// The size, in bytes, that the write-ahead log returns to after a checkpoint.
const WAL_SIZE_LIMIT: i64 = 64 * 1024 * 1024;

/// How long a connection waits for a lock that another connection holds.
const BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

impl CardDatabase {
    pub fn open(path: &Path) -> Result<Self, rusqlite::Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }

        let conn = Connection::open(path)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;",
        )?;
        // The write-ahead log shrinks back to this size after a checkpoint.
        conn.pragma_update(None, "journal_size_limit", WAL_SIZE_LIMIT)?;

        let writer = Arc::new(Mutex::new(conn));
        Self::create_tables_on(&writer)?;
        // Fold in a log that an earlier run left behind. No reader is open yet.
        Self::checkpoint_on(&writer.lock().unwrap());

        // The reader opens after the tables exist, because a read-only connection cannot create them.
        let reader = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        reader.busy_timeout(BUSY_TIMEOUT)?;

        let db = Self {
            path: path.to_path_buf(),
            conn: writer,
            reader: Arc::new(Mutex::new(reader)),
        };
        db.prime_subtype_registry();
        Ok(db)
    }

    /// Opens an in-memory SQLite card database with no filesystem state.
    pub fn open_in_memory() -> Result<Self, rusqlite::Error> {
        let conn = Connection::open_in_memory()?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let conn = Arc::new(Mutex::new(conn));
        Self::create_tables_on(&conn)?;
        let db = Self {
            path: PathBuf::from(":memory:"),
            conn: conn.clone(),
            reader: conn,
        };
        db.prime_subtype_registry();
        Ok(db)
    }

    /// Inserts a synthetic [`CardDetail`] (such as from scenario definitions) via `insert_card_json`.
    pub fn insert_card_detail(&self, detail: &CardDetail) -> Result<(), rusqlite::Error> {
        let mut obj = serde_json::json!({
            "id": detail.default_printing_id,
            "oracle_id": detail.oracle_id,
            "name": detail.name,
            "layout": detail.layout,
            "mana_cost": detail.mana_cost,
            "cmc": detail.cmc,
            "type_line": detail.type_line,
            "oracle_text": detail.oracle_text,
            "colors": detail.colors,
            "color_identity": detail.color_identity,
            "keywords": detail.keywords,
            "legalities": detail.legalities,
            "power": detail.power,
            "toughness": detail.toughness,
            "loyalty": detail.loyalty,
            "defense": detail.defense,
            "set": "scn",
            "collector_number": detail.oracle_id,
        });
        if detail.faces.len() > 1 {
            let faces: Vec<serde_json::Value> = detail
                .faces
                .iter()
                .map(|f| {
                    serde_json::json!({
                        "name": f.name,
                        "mana_cost": f.mana_cost,
                        "type_line": f.type_line,
                        "oracle_text": f.oracle_text,
                        "power": f.power,
                        "toughness": f.toughness,
                        "loyalty": f.loyalty,
                        "defense": f.defense,
                    })
                })
                .collect();
            obj.as_object_mut()
                .unwrap()
                .insert("card_faces".to_string(), serde_json::Value::Array(faces));
        }
        self.insert_card_json(&obj)
    }

    /// Teaches the text parser every subtype word that appears on a type line in the database.
    /// The parser has no committed list of subtypes, so it must be primed before it parses.
    pub fn prime_subtype_registry(&self) {
        let conn = self.reader.lock().unwrap();
        let Ok(mut stmt) = conn.prepare("SELECT DISTINCT type_line FROM cards") else {
            return;
        };
        let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) else {
            return;
        };
        for type_line in rows.flatten() {
            mtg_text::registry::register_type_line(&type_line);
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Copies the write-ahead log into the database and truncates the log. A reader that is
    /// in the middle of a query can make it stop early; the next checkpoint finishes the job.
    pub fn checkpoint(&self) {
        Self::checkpoint_on(&self.conn.lock().unwrap());
    }

    pub(crate) fn checkpoint_on(conn: &Connection) {
        // The result row reports whether a reader got in the way. Either way the data is safe.
        let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    }

    /// A value that changes whenever the card data changes: the import version and the date of
    /// each imported file. Anything computed from card data can be kept until this changes.
    pub fn data_stamp(&self) -> String {
        [
            "schema_version",
            "updated_at:oracle_cards",
            "updated_at:default_cards",
            "updated_at:rulings",
        ]
        .iter()
        .map(|key| self.get_meta(key).ok().flatten().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("|")
    }

    pub fn create_tables(&self) -> Result<(), rusqlite::Error> {
        Self::create_tables_on(&self.conn)
    }

    fn create_tables_on(writer: &Mutex<Connection>) -> Result<(), rusqlite::Error> {
        let conn = writer.lock().unwrap();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS cards (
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
            );

            CREATE TABLE IF NOT EXISTS faces (
                oracle_id TEXT NOT NULL,
                face_index INTEGER NOT NULL,
                name TEXT NOT NULL,
                mana_cost TEXT NOT NULL,
                type_line TEXT NOT NULL,
                oracle_text TEXT NOT NULL,
                power TEXT,
                toughness TEXT,
                loyalty TEXT,
                defense TEXT,
                PRIMARY KEY (oracle_id, face_index)
            );
            CREATE INDEX IF NOT EXISTS idx_faces_oracle_id ON faces(oracle_id);

            CREATE TABLE IF NOT EXISTS printings (
                printing_id TEXT PRIMARY KEY,
                oracle_id TEXT NOT NULL,
                set_code TEXT NOT NULL,
                collector_number TEXT NOT NULL,
                lang TEXT NOT NULL,
                released_at TEXT NOT NULL,
                image_status TEXT NOT NULL,
                image_uris TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_printings_oracle_id ON printings(oracle_id);
            CREATE INDEX IF NOT EXISTS idx_printings_set_num ON printings(set_code, collector_number);
            -- Finds a printing by set code and collector number in any letter case.
            CREATE INDEX IF NOT EXISTS idx_printings_set_num_folded
                ON printings(lower(set_code), lower(collector_number));

            CREATE TABLE IF NOT EXISTS names (
                folded_name TEXT NOT NULL,
                oracle_id TEXT NOT NULL,
                PRIMARY KEY (folded_name, oracle_id)
            );
            CREATE INDEX IF NOT EXISTS idx_names_folded ON names(folded_name);

            CREATE TABLE IF NOT EXISTS rulings (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                oracle_id TEXT NOT NULL,
                published_at TEXT NOT NULL,
                source TEXT NOT NULL,
                comment TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_rulings_oracle_id ON rulings(oracle_id);

            CREATE TABLE IF NOT EXISTS misses (
                query_key TEXT PRIMARY KEY,
                checked_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS parse_cache (
                oracle_id TEXT NOT NULL,
                oracle_hash TEXT NOT NULL,
                parser_version INTEGER NOT NULL,
                card_face_json TEXT NOT NULL,
                status TEXT NOT NULL,
                reason TEXT,
                PRIMARY KEY (oracle_id, parser_version)
            );
            CREATE INDEX IF NOT EXISTS idx_parse_cache_hash ON parse_cache(oracle_hash);

            -- The tokens a card makes, from its Scryfall all_parts list.
            CREATE TABLE IF NOT EXISTS token_parts (
                oracle_id TEXT NOT NULL,
                token_printing_id TEXT NOT NULL,
                PRIMARY KEY (oracle_id, token_printing_id)
            );",
        )?;
        // A database from before import version 4 has no loyalty and defense of a face. The rows
        // get their values when the import version makes the app import the cards again.
        for column in ["loyalty", "defense"] {
            let exists = conn
                .prepare("SELECT 1 FROM pragma_table_info('faces') WHERE name = ?1")?
                .exists(params![column])?;
            if !exists {
                conn.execute(&format!("ALTER TABLE faces ADD COLUMN {column} TEXT"), [])?;
            }
        }
        // Parses from any other parser build are stale.
        conn.execute(
            "DELETE FROM parse_cache WHERE parser_version != ?1",
            params![PARSER_VERSION],
        )?;

        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>, rusqlite::Error> {
        let conn = self.reader.lock().unwrap();
        conn.query_row(
            "SELECT value FROM meta WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_schema_version(&self) -> Result<Option<i32>, rusqlite::Error> {
        let val = self.get_meta("schema_version")?;
        Ok(val.and_then(|v| v.parse().ok()))
    }

    pub fn card_count(&self) -> Result<usize, rusqlite::Error> {
        let conn = self.reader.lock().unwrap();
        let count: i64 = conn.query_row("SELECT count(*) FROM cards", [], |row| row.get(0))?;
        Ok(count as usize)
    }

    pub fn is_empty(&self) -> Result<bool, rusqlite::Error> {
        Ok(self.card_count()? == 0)
    }

    /// Looks up oracle_ids matching a folded name.
    /// Empty vector = unknown.
    /// Single item = exact unique match.
    /// Multiple items = ambiguous match.
    pub fn find_by_name(&self, query_name: &str) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.reader.lock().unwrap();
        let folded = fold_name(query_name);
        let mut stmt = conn.prepare("SELECT oracle_id FROM names WHERE folded_name = ?1")?;
        let rows = stmt.query_map(params![folded], |row| row.get(0))?;

        let mut results: Vec<String> = Vec::new();
        for r in rows {
            results.push(r?);
        }

        // Filter out placeholder rows with type line 'Card // Card' and empty oracle text
        if results.len() > 1 {
            let mut non_placeholders = Vec::new();
            let mut check_stmt =
                conn.prepare("SELECT type_line, oracle_text FROM cards WHERE oracle_id = ?1")?;
            for oid in &results {
                if let Ok((tl, ot)) = check_stmt.query_row(params![oid], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                }) && tl == "Card // Card"
                    && ot.trim().is_empty()
                {
                    continue;
                }
                non_placeholders.push(oid.clone());
            }
            if !non_placeholders.is_empty() {
                results = non_placeholders;
            }
        }

        if results.len() > 1 {
            // Check if exactly one card has its primary name matching the folded query
            let mut primary_matches = Vec::new();
            let mut card_stmt = conn.prepare("SELECT name FROM cards WHERE oracle_id = ?1")?;
            for oracle_id in &results {
                if let Ok(card_name) =
                    card_stmt.query_row(params![oracle_id], |row| row.get::<_, String>(0))
                    && fold_name(&card_name) == folded
                {
                    primary_matches.push(oracle_id.clone());
                }
            }
            if primary_matches.len() == 1 {
                return Ok(primary_matches);
            }
        }

        Ok(results)
    }

    /// Searches choosable card/face names from the local card database for autocomplete
    /// (rules 201.4, 201.4b-201.4f). Excludes ignored layouts (tokens, emblems, etc.) and
    /// returns individual face names rather than combined `"A // B"` names. With a filter, only
    /// the names that a choice limited by it would accept are returned (rule 201.4a).
    pub fn search_card_names(
        &self,
        query: &str,
        filter: Option<&mtg_ir::Filter>,
        limit: usize,
    ) -> Result<Vec<CardNameSearchResult>, rusqlite::Error> {
        // With a filter every candidate has to be read, so the number of them is bounded.
        const FILTERED_CANDIDATES: usize = 4000;
        let fetch = if filter.is_some() {
            FILTERED_CANDIDATES
        } else {
            limit.max(1) * 3
        };
        let mut results: Vec<CardNameSearchResult> = Vec::new();
        for item in self.card_name_candidates(query, fetch)? {
            if results
                .iter()
                .any(|existing| existing.name.eq_ignore_ascii_case(&item.name))
            {
                continue;
            }
            if let Some(filter) = filter {
                let (def, _) = self.get_or_parse_card_def(&item.oracle_id)?;
                if !mtg_core::catalog::choosable_names_of_def(&def, Some(filter))
                    .iter()
                    .any(|m| m.canonical_name.eq_ignore_ascii_case(&item.name))
                {
                    continue;
                }
            }
            results.push(item);
            if results.len() >= limit {
                break;
            }
        }
        Ok(results)
    }

    /// The face names that contain `query`, those that start with it first.
    fn card_name_candidates(
        &self,
        query: &str,
        fetch: usize,
    ) -> Result<Vec<CardNameSearchResult>, rusqlite::Error> {
        let trimmed = query.trim();
        let conn = self.reader.lock().unwrap();
        let pattern_contains = format!("%{}%", trimmed.to_lowercase());
        let pattern_prefix = format!("{}%", trimmed.to_lowercase());
        // The layouts are constants of this program, so they can be part of the statement text.
        let ignored = crate::names::IGNORED_LAYOUTS
            .iter()
            .map(|layout| format!("'{layout}'"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut stmt = conn.prepare(&format!(
            "SELECT f.name, f.oracle_id, f.type_line
             FROM faces f
             JOIN cards c ON c.oracle_id = f.oracle_id
             WHERE c.layout NOT IN ({ignored})
               AND NOT (c.type_line = 'Card // Card' AND trim(c.oracle_text) = '')
               AND (?1 = '' OR lower(f.name) LIKE ?2)
             ORDER BY
               CASE WHEN lower(f.name) LIKE ?3 THEN 0 ELSE 1 END,
               length(f.name),
               f.name
             LIMIT ?4"
        ))?;
        let rows = stmt.query_map(
            params![trimmed, pattern_contains, pattern_prefix, fetch as i64],
            |row| {
                Ok(CardNameSearchResult {
                    name: row.get(0)?,
                    oracle_id: row.get(1)?,
                    type_line: row.get(2)?,
                })
            },
        )?;
        rows.collect()
    }

    /// Looks up a card and its printing by set code and collector number.
    pub fn find_by_set_number(
        &self,
        set: &str,
        number: &str,
    ) -> Result<Option<(String, String)>, rusqlite::Error> {
        let conn = self.reader.lock().unwrap();
        let set_lower = set.to_lowercase();
        let num_lower = number.to_lowercase();
        let res = conn
            .query_row(SET_NUMBER_QUERY, params![set_lower, num_lower], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;

        if let Some((oracle_id, printing_id)) = res {
            // Check if placeholder row
            let placeholder_check: Option<(String, bool)> = conn.query_row(
                "SELECT name, (type_line = 'Card // Card' AND (oracle_text IS NULL OR trim(oracle_text) = '')) FROM cards WHERE oracle_id = ?1",
                params![oracle_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            ).optional()?;

            if let Some((name, true)) = placeholder_check {
                let real_id_opt: Option<String> = conn.query_row(
                    "SELECT c.oracle_id FROM cards c
                     JOIN names n ON n.oracle_id = c.oracle_id
                     WHERE n.folded_name = ?1 AND (c.type_line != 'Card // Card' OR length(c.oracle_text) > 0)
                     LIMIT 1",
                    params![fold_name(&name)],
                    |row| row.get(0),
                ).optional()?;

                if let Some(real_id) = real_id_opt {
                    return Ok(Some((real_id, printing_id)));
                }
            }

            return Ok(Some((oracle_id, printing_id)));
        }

        Ok(None)
    }

    /// Fetches a full card detail with faces and rulings by oracle_id.
    pub fn get_card(&self, oracle_id: &str) -> Result<Option<CardDetail>, rusqlite::Error> {
        let conn = self.reader.lock().unwrap();
        let mut card_stmt = conn.prepare(
            "SELECT oracle_id, name, layout, mana_cost, cmc, type_line, oracle_text,
                    colors, color_identity, keywords, legalities, power, toughness,
                    loyalty, defense, default_printing_id
             FROM cards WHERE oracle_id = ?1",
        )?;

        let card_opt = card_stmt
            .query_row(params![oracle_id], |row| {
                let colors_json: String = row.get(7)?;
                let cid_json: String = row.get(8)?;
                let kw_json: String = row.get(9)?;
                let leg_json: String = row.get(10)?;

                Ok(CardDetail {
                    oracle_id: row.get(0)?,
                    name: row.get(1)?,
                    layout: row.get(2)?,
                    mana_cost: row.get(3)?,
                    cmc: row.get(4)?,
                    type_line: row.get(5)?,
                    oracle_text: row.get(6)?,
                    colors: serde_json::from_str(&colors_json).unwrap_or_default(),
                    color_identity: serde_json::from_str(&cid_json).unwrap_or_default(),
                    keywords: serde_json::from_str(&kw_json).unwrap_or_default(),
                    legalities: serde_json::from_str(&leg_json).unwrap_or_default(),
                    power: row.get(11)?,
                    toughness: row.get(12)?,
                    loyalty: row.get(13)?,
                    defense: row.get(14)?,
                    default_printing_id: row.get(15)?,
                    faces: Vec::new(),
                    rulings: Vec::new(),
                })
            })
            .optional()?;

        let mut card = match card_opt {
            Some(c) => c,
            None => return Ok(None),
        };

        if card.type_line == "Card // Card" && card.oracle_text.trim().is_empty() {
            let real_id_opt: Option<String> = conn
                .query_row(
                    "SELECT c.oracle_id FROM cards c
                 JOIN names n ON n.oracle_id = c.oracle_id
                 WHERE n.folded_name = ?1 AND c.oracle_id != ?2
                   AND (c.type_line != 'Card // Card' OR length(c.oracle_text) > 0)
                 LIMIT 1",
                    params![fold_name(&card.name), oracle_id],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(real_id) = real_id_opt {
                drop(card_stmt);
                drop(conn);
                return self.get_card(&real_id);
            }
        }

        // Query faces
        let mut faces_stmt = conn.prepare(
            "SELECT face_index, name, mana_cost, type_line, oracle_text, power, toughness,
                    loyalty, defense
             FROM faces WHERE oracle_id = ?1 ORDER BY face_index ASC",
        )?;
        let faces_iter = faces_stmt.query_map(params![oracle_id], |row| {
            Ok(CardFace {
                face_index: row.get(0)?,
                name: row.get(1)?,
                mana_cost: row.get(2)?,
                type_line: row.get(3)?,
                oracle_text: row.get(4)?,
                power: row.get(5)?,
                toughness: row.get(6)?,
                loyalty: row.get(7)?,
                defense: row.get(8)?,
            })
        })?;

        for f in faces_iter {
            card.faces.push(f?);
        }

        // Query rulings
        let mut rulings_stmt = conn.prepare(
            "SELECT published_at, source, comment
             FROM rulings WHERE oracle_id = ?1 ORDER BY published_at ASC",
        )?;
        let rulings_iter = rulings_stmt.query_map(params![oracle_id], |row| {
            Ok(CardRuling {
                published_at: row.get(0)?,
                source: row.get(1)?,
                comment: row.get(2)?,
            })
        })?;

        for r in rulings_iter {
            card.rulings.push(r?);
        }

        Ok(Some(card))
    }

    /// Looks up a card in the parse cache or parses it with mtg-text and stores the result.
    pub fn get_or_parse_card(
        &self,
        oracle_id: &str,
    ) -> Result<(mtg_ir::CardFace, SupportStatus), rusqlite::Error> {
        // 1. Query the parse cache using reader
        {
            let conn = self.reader.lock().unwrap();
            let mut stmt = conn.prepare(
                "SELECT oracle_hash, card_face_json, status, reason FROM parse_cache WHERE oracle_id = ?1 AND parser_version = ?2"
            )?;
            let cache_opt = stmt
                .query_row(params![oracle_id, PARSER_VERSION], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                    ))
                })
                .optional()?;

            if let Some((cached_hash, face_json, status_str, reason)) = cache_opt {
                let current_oracle_text: Option<String> = conn
                    .query_row(
                        "SELECT oracle_text FROM cards WHERE oracle_id = ?1",
                        params![oracle_id],
                        |row| row.get(0),
                    )
                    .optional()?;

                if let Some(ot) = current_oracle_text {
                    let current_hash = hash_oracle_text(&ot);
                    if current_hash == cached_hash {
                        let legalities_json: Option<String> = conn
                            .query_row(
                                "SELECT legalities FROM cards WHERE oracle_id = ?1",
                                params![oracle_id],
                                |row| row.get(0),
                            )
                            .optional()?;
                        let is_legal = legalities_json
                            .as_deref()
                            .map(|j| {
                                let map: HashMap<String, String> =
                                    serde_json::from_str(j).unwrap_or_default();
                                is_card_format_legal(&map)
                            })
                            .unwrap_or(true);

                        if !is_legal {
                            let face = serde_json::from_str::<mtg_ir::CardFace>(&face_json)
                                .unwrap_or_else(|_| mtg_ir::CardFace::inert(oracle_id));
                            return Ok((face, SupportStatus::not_legal_anywhere()));
                        }

                        if status_str == "implemented" {
                            if let Ok(face) = serde_json::from_str::<mtg_ir::CardFace>(&face_json) {
                                match mtg_core::support::engine_supports(&face) {
                                    Ok(()) => return Ok((face, SupportStatus::Implemented)),
                                    Err(e) => {
                                        return Ok((
                                            face,
                                            SupportStatus::Unimplemented(readable_engine_error(&e)),
                                        ));
                                    }
                                }
                            }
                        } else if status_str == "partial" {
                            if let Ok(face) = serde_json::from_str::<mtg_ir::CardFace>(&face_json) {
                                return Ok((
                                    face,
                                    SupportStatus::Partial(
                                        reason
                                            .unwrap_or_else(|| "Card uses an override".to_string()),
                                    ),
                                ));
                            }
                        } else {
                            if let Some(mut override_face) =
                                crate::overrides::get_override(oracle_id)
                            {
                                let name: String = conn
                                    .query_row(
                                        "SELECT name FROM cards WHERE oracle_id = ?1",
                                        params![oracle_id],
                                        |row| row.get(0),
                                    )
                                    .unwrap_or_else(|_| oracle_id.to_string());
                                override_face.name = name;
                                return Ok((
                                    override_face,
                                    SupportStatus::Partial("Card uses an override".to_string()),
                                ));
                            }
                            let face = serde_json::from_str::<mtg_ir::CardFace>(&face_json)
                                .unwrap_or_else(|_| mtg_ir::CardFace::inert(oracle_id));
                            return Ok((
                                face,
                                SupportStatus::Unimplemented(
                                    reason.unwrap_or_else(|| "The reason is unknown.".to_string()),
                                ),
                            ));
                        }
                    }
                }
            }
        }

        // 2. Not cached: fetch card detail and parse
        let detail = match self.get_card(oracle_id)? {
            Some(d) => d,
            None => {
                return Ok((
                    mtg_ir::CardFace::inert(oracle_id),
                    SupportStatus::Unimplemented(
                        "The card is not in the card database.".to_string(),
                    ),
                ));
            }
        };

        if is_ignored_layout(&detail.layout) {
            let inert = inert_face_from_detail(&detail);
            return Ok((
                inert,
                SupportStatus::NotPlanned(format!(
                    "The {} card layout is not planned.",
                    detail.layout
                )),
            ));
        }

        let oracle_hash = hash_oracle_text(&detail.oracle_text);

        // Attempt parsing with mtg_text
        let parse_result = mtg_text::parse_card(
            &detail.name,
            if detail.mana_cost.is_empty() {
                None
            } else {
                Some(&detail.mana_cost)
            },
            &detail.type_line,
            if detail.oracle_text.is_empty() {
                None
            } else {
                Some(&detail.oracle_text)
            },
            detail.power.as_deref(),
            detail.toughness.as_deref(),
            detail.loyalty.as_deref(),
            detail.defense.as_deref(),
        );

        let is_legal = is_card_format_legal(&detail.legalities);

        let (face, status, status_str, reason) = if !is_legal {
            let face = match parse_result {
                Ok(face) => face,
                Err(_) => inert_face_from_detail(&detail),
            };
            (
                face,
                SupportStatus::not_legal_anywhere(),
                "notPlanned",
                SupportStatus::not_legal_anywhere()
                    .reason()
                    .map(str::to_string),
            )
        } else {
            match parse_result {
                Ok(face) => match mtg_core::support::engine_supports(&face) {
                    Ok(()) => (face, SupportStatus::Implemented, "implemented", None),
                    Err(e) => {
                        let reason = readable_engine_error(&e);
                        (
                            face,
                            SupportStatus::Unimplemented(reason.clone()),
                            "unimplemented",
                            Some(reason),
                        )
                    }
                },
                Err(e) => {
                    if let Some(mut override_face) = crate::overrides::get_override(oracle_id) {
                        override_face.name = detail.name.clone();
                        let reason = "Card uses an override".to_string();
                        (
                            override_face,
                            SupportStatus::Partial(reason.clone()),
                            "partial",
                            Some(reason),
                        )
                    } else {
                        let reason = readable_parse_error(&e);
                        let inert = inert_face_from_detail(&detail);
                        (
                            inert,
                            SupportStatus::Unimplemented(reason.clone()),
                            "unimplemented",
                            Some(reason),
                        )
                    }
                }
            }
        };

        // Cache the result in SQLite
        let face_json = serde_json::to_string(&face).unwrap_or_default();
        {
            let conn = self.conn.lock().unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO parse_cache (oracle_id, oracle_hash, parser_version, card_face_json, status, reason)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![oracle_id, oracle_hash, PARSER_VERSION, face_json, status_str, reason],
            )?;
        }

        Ok((face, status))
    }

    /// Finds the oracle ids of the dungeon cards with the dungeon type, or of those without any
    /// dungeon type (rule 205.3p).
    pub fn find_dungeons(&self, subtype: Option<&str>) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.reader.lock().unwrap();
        let pattern = match subtype {
            Some(subtype) => format!("Dungeon _ {}%", subtype.trim()),
            None => "Dungeon".to_string(),
        };
        let mut stmt = conn.prepare(
            "SELECT oracle_id FROM cards WHERE type_line LIKE ?1 AND oracle_id <> ?2 ORDER BY oracle_id",
        )?;
        let rows = stmt.query_map(params![pattern, CASUAL_DUNGEON], |row| row.get(0))?;
        rows.collect()
    }

    /// The catalog of a game with these cards: the cards, the cards they refer to, and the
    /// database behind them for a card name that no deck holds (rule 201.4). Live games, runs
    /// and replays all use it, because a replay must offer and accept the same names.
    pub fn game_catalog(
        &self,
        card_ids: &std::collections::BTreeSet<String>,
    ) -> Result<DbCatalog, String> {
        let mut catalog = mtg_core::SimpleCatalog::new();
        let card_ids = self
            .with_related_cards(card_ids)
            .map_err(|e| format!("Card lookup failed: {e}"))?;
        for id in &card_ids {
            let (def, _status) = self
                .get_or_parse_card_def(id)
                .map_err(|e| format!("Card lookup failed for {id}: {e}"))?;
            catalog.add(def);
        }
        Ok(DbCatalog::new(catalog, self.clone()))
    }

    /// The cards a game needs besides the ones in the decks: the combined card that a meld
    /// card melds into (rule 713.1a) and the dungeons that a card ventures into, with or without
    /// a dungeon type (rules 701.49a, 701.49d and 727.2). The result holds the given ids and
    /// those cards.
    pub fn with_related_cards(
        &self,
        card_ids: &std::collections::BTreeSet<String>,
    ) -> Result<std::collections::BTreeSet<String>, rusqlite::Error> {
        let mut all = card_ids.clone();
        let mut pending: Vec<String> = card_ids.iter().cloned().collect();
        while let Some(id) = pending.pop() {
            let (def, _) = self.get_or_parse_card_def(&id)?;
            let mut related = RelatedCards::default();
            for face in std::iter::once(&def.face).chain(def.faces.iter()) {
                if let Ok(value) = serde_json::to_value(face) {
                    related.collect(&value);
                }
            }
            let mut found = Vec::new();
            for name in &related.meld_into {
                found.extend(self.find_by_name(name)?);
            }
            for subtype in &related.dungeon_types {
                found.extend(self.find_dungeons(subtype.as_deref())?);
            }
            for related_id in found {
                if all.insert(related_id.clone()) {
                    pending.push(related_id);
                }
            }
        }
        Ok(all)
    }

    /// Looks up a card and returns its full engine `CardDef` with all parsed faces and layout.
    pub fn get_or_parse_card_def(
        &self,
        oracle_id: &str,
    ) -> Result<(mtg_core::CardDef, SupportStatus), rusqlite::Error> {
        let detail = match self.get_card(oracle_id)? {
            Some(d) => d,
            None => {
                let inert = mtg_core::CardDef::new(oracle_id, oracle_id, Vec::new());
                return Ok((
                    inert,
                    SupportStatus::Unimplemented(
                        "The card is not in the card database.".to_string(),
                    ),
                ));
            }
        };

        let layout = mtg_ir::CardLayout::from_scryfall_layout(&detail.layout);

        if layout == mtg_ir::CardLayout::Prototype && detail.faces.len() <= 1 {
            let parsed = mtg_text::parse_card_faces(
                &detail.name,
                if detail.mana_cost.is_empty() {
                    None
                } else {
                    Some(&detail.mana_cost)
                },
                &detail.type_line,
                if detail.oracle_text.is_empty() {
                    None
                } else {
                    Some(&detail.oracle_text)
                },
                detail.power.as_deref(),
                detail.toughness.as_deref(),
                None,
                None,
            );
            match parsed {
                Ok(faces) => {
                    let mut all_engine_ok = true;
                    let mut first_err = None;
                    for f in &faces {
                        if let Err(e) = mtg_core::support::engine_supports(f) {
                            all_engine_ok = false;
                            if first_err.is_none() {
                                first_err = Some(readable_engine_error(&e));
                            }
                        }
                    }
                    let card_def = mtg_core::CardDef::with_faces(oracle_id, layout, faces);
                    if !is_card_format_legal(&detail.legalities) {
                        return Ok((card_def, SupportStatus::not_legal_anywhere()));
                    }
                    if all_engine_ok {
                        return Ok((card_def, SupportStatus::Implemented));
                    } else {
                        return Ok((
                            card_def,
                            SupportStatus::Unimplemented(first_err.unwrap_or_default()),
                        ));
                    }
                }
                Err(e) => {
                    let inert = inert_face_from_detail(&detail);
                    let card_def = mtg_core::CardDef::with_faces(oracle_id, layout, vec![inert]);
                    let status = if !is_card_format_legal(&detail.legalities) {
                        SupportStatus::not_legal_anywhere()
                    } else {
                        SupportStatus::Unimplemented(readable_parse_error(&e))
                    };
                    return Ok((card_def, status));
                }
            }
        }

        if detail.faces.len() > 1 {
            let mut parsed_faces = Vec::new();
            let mut all_ok = true;
            let mut used_override = false;
            let mut first_err = None;

            for f in &detail.faces {
                match mtg_text::parse_single_face(
                    &f.name,
                    if f.mana_cost.is_empty() {
                        None
                    } else {
                        Some(&f.mana_cost)
                    },
                    &f.type_line,
                    if f.oracle_text.is_empty() {
                        None
                    } else {
                        Some(&f.oracle_text)
                    },
                    f.power.as_deref(),
                    f.toughness.as_deref(),
                    f.loyalty.as_deref(),
                    f.defense.as_deref(),
                ) {
                    Ok(parsed) => parsed_faces.push(parsed),
                    Err(e) => {
                        if let Some(mut override_face) = crate::overrides::get_override(oracle_id) {
                            override_face.name = f.name.clone();
                            used_override = true;
                            parsed_faces.push(override_face);
                        } else {
                            all_ok = false;
                            if first_err.is_none() {
                                first_err = Some(readable_parse_error(&e));
                            }
                            parsed_faces.push(inert_face_from_record(f));
                        }
                    }
                }
            }

            let mut engine_err = None;
            if all_ok && !used_override {
                for f in &parsed_faces {
                    if let Err(e) = mtg_core::support::engine_supports(f) {
                        engine_err = Some(readable_engine_error(&e));
                        break;
                    }
                }
            }

            let card_def = mtg_core::CardDef::with_faces(oracle_id, layout, parsed_faces);
            let table_lack = mtg_core::support::table_lack(layout);
            let status = if !is_card_format_legal(&detail.legalities) {
                SupportStatus::not_legal_anywhere()
            } else if !all_ok {
                SupportStatus::Unimplemented(first_err.unwrap_or_default())
            } else if let Some(e) = engine_err {
                SupportStatus::Unimplemented(e)
            } else if let Some(lack) = table_lack {
                SupportStatus::Unimplemented(lack.message().to_string())
            } else if used_override {
                SupportStatus::Partial("Card uses an override".to_string())
            } else {
                SupportStatus::Implemented
            };
            return Ok((card_def, status));
        }

        let (face, status) = self.get_or_parse_card(oracle_id)?;
        let card_def = mtg_core::CardDef::with_faces(oracle_id, layout, vec![face]);
        Ok((card_def, status))
    }

    /// Fetches the remote image URL for a printing, face index, and size.
    pub fn get_image_url(
        &self,
        printing_id: &str,
        face_index: u32,
        size: &str,
    ) -> Result<Option<String>, rusqlite::Error> {
        let conn = self.reader.lock().unwrap();
        let uris_json: Option<String> = conn
            .query_row(
                "SELECT image_uris FROM printings WHERE printing_id = ?1",
                params![printing_id],
                |row| row.get(0),
            )
            .optional()?;

        let json_str = match uris_json {
            Some(s) => s,
            None => return Ok(None),
        };

        let map: serde_json::Value = match serde_json::from_str(&json_str) {
            Ok(v) => v,
            Err(_) => return Ok(None),
        };

        let face_key = face_index.to_string();
        let face_obj = map.get(&face_key).or_else(|| map.get("0"));

        let url = face_obj.and_then(|obj| {
            obj.get(size)
                .or_else(|| {
                    if size == "grid" {
                        obj.get("normal")
                    } else if size == "display" {
                        obj.get("large")
                    } else if size == "art" {
                        obj.get("art_crop")
                    } else {
                        None
                    }
                })
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        });

        Ok(url)
    }

    /// Checks if a query is within the 24h negative lookup cache.
    pub fn is_miss(&self, query_key: &str) -> Result<bool, rusqlite::Error> {
        let conn = self.reader.lock().unwrap();
        let now_sec = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        let checked_at: Option<i64> = conn
            .query_row(
                "SELECT checked_at FROM misses WHERE query_key = ?1",
                params![query_key],
                |row| row.get(0),
            )
            .optional()?;

        if let Some(t) = checked_at
            && now_sec - t < 24 * 3600
        {
            return Ok(true);
        }
        Ok(false)
    }

    /// Records a failed lookup in the 24h negative cache.
    pub fn record_miss(&self, query_key: &str) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let now_sec = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        conn.execute(
            "INSERT INTO misses (query_key, checked_at) VALUES (?1, ?2)
             ON CONFLICT(query_key) DO UPDATE SET checked_at = excluded.checked_at",
            params![query_key, now_sec],
        )?;
        Ok(())
    }

    /// Clears a lookup miss entry.
    pub fn clear_miss(&self, query_key: &str) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM misses WHERE query_key = ?1",
            params![query_key],
        )?;
        Ok(())
    }

    /// Finds the Scryfall printing whose art fits a token.
    ///
    /// When the card that created the token lists a matching token in its `all_parts`, that
    /// printing wins. Otherwise the default printing of any token card with the same name,
    /// power, toughness, colors, types and keywords is used. Returns `None` when nothing fits,
    /// for example for an invented token.
    pub fn find_token_printing(
        &self,
        token: &mtg_core::TokenDef,
    ) -> Result<Option<String>, rusqlite::Error> {
        let conn = self.reader.lock().unwrap();
        let read = |row: &rusqlite::Row<'_>| -> rusqlite::Result<TokenCandidate> {
            Ok(TokenCandidate {
                printing_id: row.get(0)?,
                name: row.get(1)?,
                type_line: row.get(2)?,
                oracle_text: row.get(3)?,
                power: row.get(4)?,
                toughness: row.get(5)?,
                colors: row.get(6)?,
            })
        };

        if let Some(source) = &token.source {
            let mut stmt = conn.prepare_cached(
                "SELECT p.printing_id, c.name, c.type_line, c.oracle_text, c.power, c.toughness,
                        c.colors
                 FROM token_parts t
                 JOIN printings p ON p.printing_id = t.token_printing_id
                 JOIN cards c ON c.oracle_id = p.oracle_id
                 WHERE t.oracle_id = ?1
                 ORDER BY p.released_at DESC, p.printing_id",
            )?;
            for candidate in stmt.query_map(params![source], read)? {
                let candidate = candidate?;
                if candidate.fits(token) {
                    return Ok(Some(candidate.printing_id));
                }
            }
        }

        let mut stmt = conn.prepare_cached(
            "SELECT c.default_printing_id, c.name, c.type_line, c.oracle_text, c.power,
                    c.toughness, c.colors
             FROM cards c
             WHERE c.layout = 'token' AND c.name = ?1
             ORDER BY c.oracle_id",
        )?;
        for candidate in stmt.query_map(params![token_card_name(token)], read)? {
            let candidate = candidate?;
            if candidate.fits(token) {
                return Ok(Some(candidate.printing_id));
            }
        }
        Ok(None)
    }

    /// Inserts a single card object returned from Scryfall API.
    pub fn insert_card_json(&self, card: &serde_json::Value) -> Result<(), rusqlite::Error> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        insert_card(&tx, card)?;
        insert_printing(&tx, card)?;
        tx.commit()?;
        Ok(())
    }
}

/// The name a token card has on Scryfall: its subtypes, or the name the token was given.
fn token_card_name(token: &mtg_core::TokenDef) -> String {
    if token.subtypes.is_empty() {
        token
            .name
            .trim_end_matches(" token")
            .trim_end_matches(" Token")
            .to_string()
    } else {
        token.subtypes.join(" ")
    }
}

/// A token card from the database that may show a token's art.
struct TokenCandidate {
    printing_id: String,
    name: String,
    type_line: String,
    oracle_text: String,
    power: Option<String>,
    toughness: Option<String>,
    colors: String,
}

impl TokenCandidate {
    /// Whether this token card has the same characteristics as the token.
    fn fits(&self, token: &mtg_core::TokenDef) -> bool {
        let same_number = |text: &Option<String>, value: Option<i32>| {
            text.as_deref() == value.map(|v| v.to_string()).as_deref()
        };
        if self.name != token_card_name(token)
            || !same_number(&self.power, token.power)
            || !same_number(&self.toughness, token.toughness)
        {
            return false;
        }

        let mut colors: Vec<String> = serde_json::from_str(&self.colors).unwrap_or_default();
        colors.sort();
        let mut wanted: Vec<String> = token
            .colors
            .iter()
            .map(|c| color_letter(*c).to_string())
            .collect();
        wanted.sort();
        if colors != wanted {
            return false;
        }

        let type_words: Vec<String> = self
            .type_line
            .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '\'')
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect();
        let has_word = |w: &str| type_words.iter().any(|t| t == &w.to_lowercase());
        let types_fit = token.card_types.iter().all(|t| has_word(&format!("{t:?}")))
            && token.subtypes.iter().all(|s| has_word(s));
        if !types_fit {
            return false;
        }

        // The rules text must be the token's keywords and nothing else.
        let squash = |s: &str| -> String {
            s.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect()
        };
        let mut printed: Vec<String> = self
            .oracle_text
            .lines()
            .flat_map(|line| line.split(','))
            .map(squash)
            .filter(|s| !s.is_empty())
            .collect();
        printed.sort();
        let mut keywords: Vec<String> = token
            .keywords
            .iter()
            .map(|k| squash(&format!("{k:?}")))
            .collect();
        keywords.sort();
        printed == keywords
    }
}

fn color_letter(color: mtg_ir::mana::Color) -> &'static str {
    match color {
        mtg_ir::mana::Color::White => "W",
        mtg_ir::mana::Color::Blue => "U",
        mtg_ir::mana::Color::Black => "B",
        mtg_ir::mana::Color::Red => "R",
        mtg_ir::mana::Color::Green => "G",
    }
}

/// Returns the faces of a card that are different cards.
///
/// Some printings carry two faces that are the same card, such as a reversible printing with a
/// second piece of art. Such a card keeps only its front face. Returns `None` for a card
/// object without a face list.
pub fn distinct_faces(card: &serde_json::Value) -> Option<&[serde_json::Value]> {
    let faces = card.get("card_faces")?.as_array()?;
    let first = faces.first()?;
    let first_name = first.get("name").and_then(|v| v.as_str());
    let all_same_card = faces
        .iter()
        .all(|f| f.get("name").and_then(|v| v.as_str()) == first_name);
    if all_same_card {
        Some(&faces[..1])
    } else {
        Some(faces.as_slice())
    }
}

fn str_field<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(|v| v.as_str())
}

fn json_field(value: &serde_json::Value, key: &str, default: serde_json::Value) -> String {
    serde_json::to_string(value.get(key).unwrap_or(&default)).unwrap_or_default()
}

/// Returns the oracle id of a card object. Some reversible printings have it only on their faces.
fn card_oracle_id(card: &serde_json::Value) -> Option<&str> {
    str_field(card, "oracle_id").or_else(|| {
        card.get("card_faces")
            .and_then(|v| v.as_array())
            .and_then(|faces| faces.first())
            .and_then(|f| str_field(f, "oracle_id"))
    })
}

/// Inserts or replaces the card data of one card object: the card row, its faces and its names.
///
/// The bulk import calls this only for `oracle_cards` entries, so the card data never depends on
/// which printing of a card happens to come last. The printing itself goes in with
/// [`insert_printing`].
pub fn insert_card(conn: &Connection, card: &serde_json::Value) -> Result<(), rusqlite::Error> {
    let (Some(printing_id), Some(oracle_id)) = (str_field(card, "id"), card_oracle_id(card)) else {
        return Ok(());
    };

    let faces = distinct_faces(card);
    // A card whose faces are all the same card is a one-face card.
    let single_face = faces.filter(|f| f.len() == 1).and_then(|f| f.first());

    let layout = str_field(card, "layout").unwrap_or("normal");
    let name = match single_face {
        Some(face) => str_field(face, "name").unwrap_or(""),
        None => str_field(card, "name").unwrap_or(""),
    };
    // A field that the card object leaves out comes from its only face, if it has one.
    let field = |key: &str| -> Option<&str> {
        str_field(card, key).or_else(|| single_face.and_then(|f| str_field(f, key)))
    };
    let type_line = field("type_line").unwrap_or("");
    mtg_text::registry::register_type_line(type_line);
    let mut mana_cost = field("mana_cost").unwrap_or("").to_string();
    let mut oracle_text = field("oracle_text").unwrap_or("").to_string();

    if let Some(faces) = faces {
        if mana_cost.is_empty() {
            let costs: Vec<&str> = faces
                .iter()
                .filter_map(|f| str_field(f, "mana_cost"))
                .filter(|mc| !mc.is_empty())
                .collect();
            mana_cost = costs.join(" // ");
        }
        if oracle_text.is_empty() {
            let texts: Vec<&str> = faces
                .iter()
                .filter_map(|f| str_field(f, "oracle_text"))
                .collect();
            oracle_text = texts.join("\n//\n");
        }
    }

    conn.execute(
        "INSERT INTO cards (
            oracle_id, name, layout, mana_cost, cmc, type_line, oracle_text,
            colors, color_identity, keywords, legalities, power, toughness,
            loyalty, defense, default_printing_id
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
        ON CONFLICT(oracle_id) DO UPDATE SET
            name = excluded.name,
            layout = excluded.layout,
            mana_cost = excluded.mana_cost,
            cmc = excluded.cmc,
            type_line = excluded.type_line,
            oracle_text = excluded.oracle_text,
            colors = excluded.colors,
            color_identity = excluded.color_identity,
            keywords = excluded.keywords,
            legalities = excluded.legalities,
            power = excluded.power,
            toughness = excluded.toughness,
            loyalty = excluded.loyalty,
            defense = excluded.defense",
        params![
            oracle_id,
            name,
            layout,
            mana_cost,
            card.get("cmc").and_then(|v| v.as_f64()).unwrap_or(0.0),
            type_line,
            oracle_text,
            json_field(card, "colors", serde_json::json!([])),
            json_field(card, "color_identity", serde_json::json!([])),
            json_field(card, "keywords", serde_json::json!([])),
            json_field(card, "legalities", serde_json::json!({})),
            field("power"),
            field("toughness"),
            field("loyalty"),
            field("defense"),
            printing_id
        ],
    )?;

    // Replace the faces, names and token parts, so that an earlier copy of this card leaves
    // nothing behind.
    conn.execute("DELETE FROM faces WHERE oracle_id = ?1", params![oracle_id])?;
    conn.execute("DELETE FROM names WHERE oracle_id = ?1", params![oracle_id])?;
    conn.execute(
        "DELETE FROM token_parts WHERE oracle_id = ?1",
        params![oracle_id],
    )?;

    let mut insert_part = conn.prepare_cached(
        "INSERT OR IGNORE INTO token_parts (oracle_id, token_printing_id) VALUES (?1, ?2)",
    )?;
    for part in card
        .get("all_parts")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
    {
        if str_field(part, "component") == Some("token")
            && let Some(part_id) = str_field(part, "id")
            && part_id != printing_id
        {
            insert_part.execute(params![oracle_id, part_id])?;
        }
    }

    let mut insert_face = conn.prepare_cached(
        "INSERT INTO faces (
            oracle_id, face_index, name, mana_cost, type_line, oracle_text, power, toughness,
            loyalty, defense
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )?;
    match faces {
        Some(faces) if faces.len() > 1 => {
            for (idx, f) in faces.iter().enumerate() {
                insert_face.execute(params![
                    oracle_id,
                    idx as u32,
                    str_field(f, "name").unwrap_or(name),
                    str_field(f, "mana_cost").unwrap_or(""),
                    str_field(f, "type_line").unwrap_or(""),
                    str_field(f, "oracle_text").unwrap_or(""),
                    str_field(f, "power"),
                    str_field(f, "toughness"),
                    str_field(f, "loyalty"),
                    str_field(f, "defense"),
                ])?;
            }
        }
        _ => {
            insert_face.execute(params![
                oracle_id,
                0u32,
                name,
                mana_cost,
                type_line,
                oracle_text,
                field("power"),
                field("toughness"),
                field("loyalty"),
                field("defense"),
            ])?;
        }
    }

    if !is_ignored_layout(layout) {
        let mut insert_name = conn.prepare_cached(
            "INSERT OR IGNORE INTO names (folded_name, oracle_id) VALUES (?1, ?2)",
        )?;
        let mut add_name = |raw: &str| -> Result<(), rusqlite::Error> {
            let folded = fold_name(raw);
            if !folded.is_empty() {
                insert_name.execute(params![folded, oracle_id])?;
            }
            Ok(())
        };

        add_name(name)?;
        // The full name of a card whose faces are all the same card, for example "A // A".
        if let Some(full) = str_field(card, "name") {
            add_name(full)?;
        }
        for f in faces.unwrap_or_default() {
            if let Some(face_name) = str_field(f, "name") {
                add_name(face_name)?;
            }
        }
        if let Some((front, _)) = name.split_once("//") {
            add_name(front.trim())?;
        }
    }

    Ok(())
}

/// Inserts or replaces one printing of a card, with an image for each face that is a different
/// card.
pub fn insert_printing(conn: &Connection, card: &serde_json::Value) -> Result<(), rusqlite::Error> {
    let (Some(printing_id), Some(oracle_id)) = (str_field(card, "id"), card_oracle_id(card)) else {
        return Ok(());
    };

    let mut face_images = HashMap::new();
    for (idx, f) in distinct_faces(card).unwrap_or_default().iter().enumerate() {
        if let Some(uris) = f.get("image_uris") {
            face_images.insert(idx.to_string(), uris.clone());
        }
    }
    if face_images.is_empty()
        && let Some(uris) = card.get("image_uris")
    {
        face_images.insert("0".to_string(), uris.clone());
    }
    let image_uris_json = serde_json::to_string(&face_images).unwrap_or_else(|_| "{}".to_string());

    conn.prepare_cached(
        "INSERT INTO printings (
            printing_id, oracle_id, set_code, collector_number, lang, released_at, image_status, image_uris
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
        ON CONFLICT(printing_id) DO UPDATE SET
            oracle_id = excluded.oracle_id,
            set_code = excluded.set_code,
            collector_number = excluded.collector_number,
            lang = excluded.lang,
            released_at = excluded.released_at,
            image_status = excluded.image_status,
            image_uris = excluded.image_uris",
    )?
    .execute(params![
        printing_id,
        oracle_id,
        str_field(card, "set").unwrap_or(""),
        str_field(card, "collector_number").unwrap_or(""),
        str_field(card, "lang").unwrap_or("en"),
        str_field(card, "released_at").unwrap_or(""),
        str_field(card, "image_status").unwrap_or("missing"),
        image_uris_json
    ])?;

    Ok(())
}

/// Card catalog backed by an in-memory `SimpleCatalog` for deck cards and `CardDatabase` for
/// the full Oracle card reference (rule 201.4) and creature subtypes (rule 205.3e).
pub struct DbCatalog {
    inner: mtg_core::SimpleCatalog,
    db: CardDatabase,
}

impl DbCatalog {
    pub fn new(inner: mtg_core::SimpleCatalog, db: CardDatabase) -> Self {
        Self { inner, db }
    }
}

impl mtg_core::CardCatalog for DbCatalog {
    fn dungeons(&self, subtype: Option<&str>) -> Vec<String> {
        self.inner.dungeons(subtype)
    }

    fn peek(&self, card_id: &str) -> Option<&mtg_core::CardDef> {
        self.inner.peek(card_id)
    }

    fn get_by_name(&self, name: &str) -> Option<mtg_core::CardDef> {
        if let Some(def) = self.inner.get_by_name(name) {
            return Some(def);
        }
        let ids = self.db.find_by_name(name).ok()?;
        for id in ids {
            if let Ok((def, _)) = self.db.get_or_parse_card_def(&id) {
                return Some(def);
            }
        }
        None
    }

    fn validate_card_name(
        &self,
        name: &str,
        filter: Option<&mtg_ir::Filter>,
    ) -> Result<mtg_core::catalog::CardNameMatch, String> {
        if let Ok(m) = self.inner.validate_card_name(name, filter) {
            return Ok(m);
        }
        let trimmed = name.trim();
        let ids = self
            .db
            .find_by_name(trimmed)
            .map_err(|e| format!("Card lookup failed: {e}"))?;
        let mut last_err: Option<String> = None;
        for id in ids {
            if let Ok((def, _)) = self.db.get_or_parse_card_def(&id) {
                match mtg_core::catalog::validate_card_def_name(&def, trimmed, filter) {
                    Ok(m) => return Ok(m),
                    Err(e) => last_err = Some(e),
                }
            }
        }
        Err(last_err.unwrap_or_else(|| format!("'{trimmed}' is not a recognized card name")))
    }

    fn sample_card_names(
        &self,
        filter: Option<&mtg_ir::Filter>,
        limit: usize,
    ) -> Vec<mtg_core::catalog::CardNameMatch> {
        let mut out = self.inner.sample_card_names(filter, limit);
        if out.len() >= limit {
            return out;
        }
        for item in self
            .db
            .search_card_names("", filter, limit)
            .unwrap_or_default()
        {
            if out.len() >= limit {
                break;
            }
            let Ok((def, _)) = self.db.get_or_parse_card_def(&item.oracle_id) else {
                continue;
            };
            let found = mtg_core::catalog::choosable_names_of_def(&def, filter)
                .into_iter()
                .find(|m| m.canonical_name.eq_ignore_ascii_case(&item.name));
            if let Some(found) = found
                && !out
                    .iter()
                    .any(|e| e.canonical_name.eq_ignore_ascii_case(&found.canonical_name))
            {
                out.push(found);
            }
        }
        out
    }

    fn catalog_creature_subtypes(&self) -> Vec<String> {
        let mut out = mtg_text::registry::all_creature_subtypes();
        for st in self.inner.catalog_creature_subtypes() {
            if !out.iter().any(|s| s.eq_ignore_ascii_case(&st)) {
                out.push(st);
            }
        }
        out.sort();
        out
    }
}

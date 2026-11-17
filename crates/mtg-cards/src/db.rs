//! SQLite card database storage, schema management, and queries.

use crate::names::{fold_name, is_ignored_layout};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: i32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CardFace {
    pub face_index: u32,
    pub name: String,
    pub mana_cost: String,
    pub type_line: String,
    pub oracle_text: String,
    pub power: Option<String>,
    pub toughness: Option<String>,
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
    pub faces: Vec<CardFace>,
    pub rulings: Vec<CardRuling>,
}

#[derive(Clone)]
pub struct CardDatabase {
    pub(crate) path: PathBuf,
    pub(crate) conn: Arc<Mutex<Connection>>,
}

impl CardDatabase {
    pub fn open(path: &Path) -> Result<Self, rusqlite::Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }

        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;",
        )?;

        let db = Self {
            path: path.to_path_buf(),
            conn: Arc::new(Mutex::new(conn)),
        };

        db.create_tables()?;
        Ok(db)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn create_tables(&self) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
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
            );",
        )?;

        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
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
        let conn = self.conn.lock().unwrap();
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
        let conn = self.conn.lock().unwrap();
        let folded = fold_name(query_name);
        let mut stmt = conn.prepare("SELECT oracle_id FROM names WHERE folded_name = ?1")?;
        let rows = stmt.query_map(params![folded], |row| row.get(0))?;

        let mut results: Vec<String> = Vec::new();
        for r in rows {
            results.push(r?);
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

    /// Looks up a card and its printing by set code and collector number.
    pub fn find_by_set_number(
        &self,
        set: &str,
        number: &str,
    ) -> Result<Option<(String, String)>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let set_lower = set.to_lowercase();
        let num_lower = number.to_lowercase();
        conn.query_row(
            "SELECT oracle_id, printing_id FROM printings WHERE lower(set_code) = ?1 AND lower(collector_number) = ?2 LIMIT 1",
            params![set_lower, num_lower],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
    }

    /// Fetches a full card detail with faces and rulings by oracle_id.
    pub fn get_card(&self, oracle_id: &str) -> Result<Option<CardDetail>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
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

        // Query faces
        let mut faces_stmt = conn.prepare(
            "SELECT face_index, name, mana_cost, type_line, oracle_text, power, toughness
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

    /// Fetches the remote image URL for a printing, face index, and size.
    pub fn get_image_url(
        &self,
        printing_id: &str,
        face_index: u32,
        size: &str,
    ) -> Result<Option<String>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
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
        let conn = self.conn.lock().unwrap();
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

    /// Inserts a single card object returned from Scryfall API.
    pub fn insert_card_json(&self, card: &serde_json::Value) -> Result<(), rusqlite::Error> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        insert_single_card(&tx, card)?;
        tx.commit()?;
        Ok(())
    }
}

/// Helper to insert a single card JSON object into cards, faces, printings, and names.
pub fn insert_single_card(
    conn: &Connection,
    card: &serde_json::Value,
) -> Result<(), rusqlite::Error> {
    let printing_id = match card.get("id").and_then(|v| v.as_str()) {
        Some(id) => id.to_string(),
        None => return Ok(()),
    };

    let oracle_id = card
        .get("oracle_id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| {
            card.get("card_faces")
                .and_then(|v| v.as_array())
                .and_then(|faces| faces.first())
                .and_then(|f| f.get("oracle_id"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        });

    let oracle_id = match oracle_id {
        Some(oid) => oid,
        None => return Ok(()),
    };

    let name = card.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let layout = card
        .get("layout")
        .and_then(|v| v.as_str())
        .unwrap_or("normal");
    let cmc = card.get("cmc").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let type_line = card.get("type_line").and_then(|v| v.as_str()).unwrap_or("");

    let colors_json =
        serde_json::to_string(&card.get("colors").cloned().unwrap_or(serde_json::json!([])))
            .unwrap();
    let cid_json = serde_json::to_string(
        &card
            .get("color_identity")
            .cloned()
            .unwrap_or(serde_json::json!([])),
    )
    .unwrap();
    let kw_json = serde_json::to_string(
        &card
            .get("keywords")
            .cloned()
            .unwrap_or(serde_json::json!([])),
    )
    .unwrap();
    let leg_json = serde_json::to_string(
        &card
            .get("legalities")
            .cloned()
            .unwrap_or(serde_json::json!({})),
    )
    .unwrap();

    let power = card.get("power").and_then(|v| v.as_str());
    let toughness = card.get("toughness").and_then(|v| v.as_str());
    let loyalty = card.get("loyalty").and_then(|v| v.as_str());
    let defense = card.get("defense").and_then(|v| v.as_str());

    let mut mana_cost = card
        .get("mana_cost")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut oracle_text = card
        .get("oracle_text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let faces_array = card.get("card_faces").and_then(|v| v.as_array());

    if let Some(faces) = faces_array {
        if mana_cost.is_empty() && !faces.is_empty() {
            let mut face_costs = Vec::new();
            for f in faces {
                if let Some(mc) = f.get("mana_cost").and_then(|v| v.as_str())
                    && !mc.is_empty()
                {
                    face_costs.push(mc);
                }
            }
            mana_cost = face_costs.join(" // ");
        }

        if oracle_text.is_empty() {
            let mut face_texts = Vec::new();
            for f in faces {
                if let Some(txt) = f.get("oracle_text").and_then(|v| v.as_str()) {
                    face_texts.push(txt);
                }
            }
            oracle_text = face_texts.join("\n//\n");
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
            cmc,
            type_line,
            oracle_text,
            colors_json,
            cid_json,
            kw_json,
            leg_json,
            power,
            toughness,
            loyalty,
            defense,
            printing_id
        ],
    )?;

    // Insert faces
    if let Some(faces) = faces_array {
        for (idx, f) in faces.iter().enumerate() {
            let f_name = f.get("name").and_then(|v| v.as_str()).unwrap_or(name);
            let f_mc = f.get("mana_cost").and_then(|v| v.as_str()).unwrap_or("");
            let f_tl = f.get("type_line").and_then(|v| v.as_str()).unwrap_or("");
            let f_ot = f.get("oracle_text").and_then(|v| v.as_str()).unwrap_or("");
            let f_pow = f.get("power").and_then(|v| v.as_str());
            let f_tou = f.get("toughness").and_then(|v| v.as_str());

            conn.execute(
                "INSERT INTO faces (
                    oracle_id, face_index, name, mana_cost, type_line, oracle_text, power, toughness
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(oracle_id, face_index) DO UPDATE SET
                    name = excluded.name,
                    mana_cost = excluded.mana_cost,
                    type_line = excluded.type_line,
                    oracle_text = excluded.oracle_text,
                    power = excluded.power,
                    toughness = excluded.toughness",
                params![
                    oracle_id, idx as u32, f_name, f_mc, f_tl, f_ot, f_pow, f_tou
                ],
            )?;
        }
    } else {
        conn.execute(
            "INSERT INTO faces (
                oracle_id, face_index, name, mana_cost, type_line, oracle_text, power, toughness
            ) VALUES (?1, 0, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(oracle_id, face_index) DO UPDATE SET
                name = excluded.name,
                mana_cost = excluded.mana_cost,
                type_line = excluded.type_line,
                oracle_text = excluded.oracle_text,
                power = excluded.power,
                toughness = excluded.toughness",
            params![
                oracle_id,
                name,
                mana_cost,
                type_line,
                oracle_text,
                power,
                toughness
            ],
        )?;
    }

    // Insert into names index if layout is not ignored
    if !is_ignored_layout(layout) {
        let folded_full = fold_name(name);
        if !folded_full.is_empty() {
            conn.execute(
                "INSERT OR IGNORE INTO names (folded_name, oracle_id) VALUES (?1, ?2)",
                params![folded_full, oracle_id],
            )?;
        }

        if let Some(faces) = faces_array {
            for f in faces {
                if let Some(fn_str) = f.get("name").and_then(|v| v.as_str()) {
                    let folded_face = fold_name(fn_str);
                    if !folded_face.is_empty() {
                        conn.execute(
                            "INSERT OR IGNORE INTO names (folded_name, oracle_id) VALUES (?1, ?2)",
                            params![folded_face, oracle_id],
                        )?;
                    }
                }
            }
        }

        // Front face name if separated by "//"
        if let Some((front, _)) = name.split_once("//") {
            let folded_front = fold_name(front.trim());
            if !folded_front.is_empty() {
                conn.execute(
                    "INSERT OR IGNORE INTO names (folded_name, oracle_id) VALUES (?1, ?2)",
                    params![folded_front, oracle_id],
                )?;
            }
        }
    }

    // Insert printing
    let set_code = card.get("set").and_then(|v| v.as_str()).unwrap_or("");
    let collector_number = card
        .get("collector_number")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let lang = card.get("lang").and_then(|v| v.as_str()).unwrap_or("en");
    let released_at = card
        .get("released_at")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let image_status = card
        .get("image_status")
        .and_then(|v| v.as_str())
        .unwrap_or("missing");

    let mut face_image_map = HashMap::new();
    if let Some(faces) = faces_array {
        for (idx, f) in faces.iter().enumerate() {
            if let Some(uris) = f.get("image_uris") {
                face_image_map.insert(idx.to_string(), uris.clone());
            }
        }
    }

    if face_image_map.is_empty()
        && let Some(uris) = card.get("image_uris")
    {
        face_image_map.insert("0".to_string(), uris.clone());
    }

    let image_uris_json =
        serde_json::to_string(&face_image_map).unwrap_or_else(|_| "{}".to_string());

    conn.execute(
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
        params![
            printing_id,
            oracle_id,
            set_code,
            collector_number,
            lang,
            released_at,
            image_status,
            image_uris_json
        ],
    )?;

    Ok(())
}

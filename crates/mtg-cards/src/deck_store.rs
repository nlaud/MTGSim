//! Deck persistence in data/decks/ with atomic file writes and slug validation.

use crate::db::CardDatabase;
use crate::decklist::{DeckSection, parse_decklist};
use crate::format::FormatKey;
use crate::validate::validate_deck;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ResolvedCardRef {
    pub name: String,
    pub oracle_id: Option<String>,
    pub printing_id: Option<String>,
    pub quantity: u32,
    pub section: DeckSection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DeckMetadata {
    pub name: String,
    pub format: FormatKey,
    pub cards: Vec<ResolvedCardRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DeckSummary {
    pub slug: String,
    pub name: String,
    pub format: FormatKey,
    pub card_count: u32,
    pub problem_count: u32,
    pub is_legal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DeckDetail {
    pub slug: String,
    pub name: String,
    pub format: FormatKey,
    pub text: String,
}

/// Validates that a slug contains only lowercase letters, digits, and hyphens,
/// with no leading, trailing, or double hyphens (matching ^[a-z0-9]+(-[a-z0-9]+)*$).
pub fn is_valid_slug(slug: &str) -> bool {
    if slug.is_empty() {
        return false;
    }
    let parts: Vec<&str> = slug.split('-').collect();
    for p in parts {
        if p.is_empty() {
            return false;
        }
        for c in p.chars() {
            if !c.is_ascii_lowercase() && !c.is_ascii_digit() {
                return false;
            }
        }
    }
    true
}

/// Builds a slug from a display name.
pub fn generate_base_slug(display_name: &str) -> String {
    let mut slug = String::new();
    let mut last_was_hyphen = false;
    for c in display_name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
            last_was_hyphen = false;
        } else if !last_was_hyphen && !slug.is_empty() {
            slug.push('-');
            last_was_hyphen = true;
        }
    }
    let trimmed = slug.trim_end_matches('-');
    if trimmed.is_empty() {
        "deck".to_string()
    } else {
        trimmed.to_string()
    }
}

/// A deck summary, kept until the deck's files or the card data change.
struct CachedSummary {
    /// The deck's text and metadata files, exactly as they were read.
    text: String,
    meta: String,
    /// The card data the summary was checked against (see `CardDatabase::data_stamp`).
    data_stamp: String,
    summary: DeckSummary,
}

pub struct DeckStore {
    decks_dir: PathBuf,
    /// Summaries by slug. Validating a deck is the costly part of listing decks, and the
    /// list is asked for often, so each deck is checked again only when it changed.
    summaries: Mutex<HashMap<String, CachedSummary>>,
    /// How many decks the list has validated, for tests.
    validations: AtomicUsize,
}

impl DeckStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            decks_dir: data_dir.join("decks"),
            summaries: Mutex::new(HashMap::new()),
            validations: AtomicUsize::new(0),
        }
    }

    /// How many decks `list` has validated so far, for tests.
    pub fn validation_count(&self) -> usize {
        self.validations.load(Ordering::Relaxed)
    }

    pub fn decks_dir(&self) -> &Path {
        &self.decks_dir
    }

    fn ensure_dir(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.decks_dir)
            .map_err(|e| format!("Failed to create decks dir: {e}"))
    }

    fn unique_slug(&self, base_slug: &str, exclude_slug: Option<&str>) -> String {
        let mut candidate = base_slug.to_string();
        let mut counter = 2;
        while self.slug_exists(&candidate) {
            if let Some(exc) = exclude_slug
                && candidate == exc
            {
                break;
            }
            candidate = format!("{base_slug}-{counter}");
            counter += 1;
        }
        candidate
    }

    fn slug_exists(&self, slug: &str) -> bool {
        self.decks_dir.join(format!("{slug}.txt")).exists()
    }

    /// Lists all decks in data/decks/, with card count, problems, and legality.
    /// A deck is validated again only when its files or the card data changed since the
    /// last list.
    pub fn list(&self, db: Option<&CardDatabase>) -> Result<Vec<DeckSummary>, String> {
        self.ensure_dir()?;
        let mut summaries = Vec::new();

        let entries = match std::fs::read_dir(&self.decks_dir) {
            Ok(iter) => iter,
            Err(_) => return Ok(summaries),
        };

        let data_stamp = db.map(CardDatabase::data_stamp).unwrap_or_default();
        let mut cache = self.summaries.lock().unwrap_or_else(|e| e.into_inner());
        let mut seen = Vec::new();

        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("txt") {
                continue;
            }
            let Some(file_stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !is_valid_slug(file_stem) {
                continue;
            }
            let slug = file_stem.to_string();
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let json_path = self.decks_dir.join(format!("{slug}.json"));
            let meta = std::fs::read_to_string(&json_path).unwrap_or_default();
            seen.push(slug.clone());

            if let Some(cached) = cache.get(&slug)
                && cached.text == text
                && cached.meta == meta
                && cached.data_stamp == data_stamp
            {
                summaries.push(cached.summary.clone());
                continue;
            }

            let summary = self.summarize(&slug, &text, &meta, db);
            summaries.push(summary.clone());
            cache.insert(
                slug,
                CachedSummary {
                    text,
                    meta,
                    data_stamp: data_stamp.clone(),
                    summary,
                },
            );
        }

        // Forget decks that were deleted.
        cache.retain(|slug, _| seen.contains(slug));

        summaries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(summaries)
    }

    /// Validates one deck for the list.
    fn summarize(
        &self,
        slug: &str,
        text: &str,
        meta: &str,
        db: Option<&CardDatabase>,
    ) -> DeckSummary {
        self.validations.fetch_add(1, Ordering::Relaxed);
        let (name, format) = match serde_json::from_str::<DeckMetadata>(meta) {
            Ok(meta) => (meta.name, meta.format),
            Err(_) => (slug.to_string(), FormatKey::Freeform),
        };
        let report = validate_deck(&parse_decklist(text), format, db);
        let card_count = report.totals.deck_count
            + report.totals.sideboard_count
            + report.totals.commander_count;
        let problem_count = report.problems.len() as u32;
        DeckSummary {
            slug: slug.to_string(),
            name,
            format,
            card_count,
            problem_count,
            is_legal: problem_count == 0,
        }
    }

    /// Fetches a deck by slug.
    pub fn get(&self, slug: &str) -> Result<Option<DeckDetail>, String> {
        if !is_valid_slug(slug) {
            return Err(format!("Invalid slug format: '{slug}'"));
        }

        let txt_path = self.decks_dir.join(format!("{slug}.txt"));
        if !txt_path.exists() {
            return Ok(None);
        }

        let text = std::fs::read_to_string(&txt_path)
            .map_err(|e| format!("Failed to read decklist file: {e}"))?;

        let json_path = self.decks_dir.join(format!("{slug}.json"));
        let (name, format) = if json_path.exists() {
            let json_str = std::fs::read_to_string(&json_path).unwrap_or_default();
            if let Ok(meta) = serde_json::from_str::<DeckMetadata>(&json_str) {
                (meta.name, meta.format)
            } else {
                (slug.to_string(), FormatKey::Freeform)
            }
        } else {
            (slug.to_string(), FormatKey::Freeform)
        };

        Ok(Some(DeckDetail {
            slug: slug.to_string(),
            name,
            format,
            text,
        }))
    }

    /// Creates a new deck with generated slug.
    pub fn create(
        &self,
        name: &str,
        format: FormatKey,
        text: &str,
        db: Option<&CardDatabase>,
    ) -> Result<DeckDetail, String> {
        self.ensure_dir()?;
        let base_slug = generate_base_slug(name);
        let slug = self.unique_slug(&base_slug, None);

        self.save_files(&slug, name, format, text, db)?;

        Ok(DeckDetail {
            slug,
            name: name.to_string(),
            format,
            text: text.to_string(),
        })
    }

    /// Saves an existing deck.
    pub fn save(
        &self,
        slug: &str,
        new_name: Option<&str>,
        format: FormatKey,
        text: &str,
        db: Option<&CardDatabase>,
    ) -> Result<DeckDetail, String> {
        if !is_valid_slug(slug) {
            return Err(format!("Invalid slug: '{slug}'"));
        }
        self.ensure_dir()?;

        let current = self
            .get(slug)?
            .ok_or_else(|| format!("Deck '{slug}' does not exist"))?;

        let name = new_name.unwrap_or(&current.name);

        // If the name changed, rename the deck slug
        if name != current.name {
            return self.rename(slug, name, format, text, db);
        }

        self.save_files(slug, name, format, text, db)?;

        Ok(DeckDetail {
            slug: slug.to_string(),
            name: name.to_string(),
            format,
            text: text.to_string(),
        })
    }

    /// Renames a deck, updating both slug and files.
    pub fn rename(
        &self,
        old_slug: &str,
        new_name: &str,
        format: FormatKey,
        text: &str,
        db: Option<&CardDatabase>,
    ) -> Result<DeckDetail, String> {
        if !is_valid_slug(old_slug) {
            return Err(format!("Invalid slug: '{old_slug}'"));
        }
        self.ensure_dir()?;

        let old_txt = self.decks_dir.join(format!("{old_slug}.txt"));
        let old_json = self.decks_dir.join(format!("{old_slug}.json"));

        let base_slug = generate_base_slug(new_name);
        let new_slug = self.unique_slug(&base_slug, Some(old_slug));

        if new_slug != old_slug {
            let _ = std::fs::remove_file(&old_txt);
            let _ = std::fs::remove_file(&old_json);
        }

        self.save_files(&new_slug, new_name, format, text, db)?;

        Ok(DeckDetail {
            slug: new_slug,
            name: new_name.to_string(),
            format,
            text: text.to_string(),
        })
    }

    /// Duplicates a deck with name "<name> copy".
    pub fn duplicate(&self, slug: &str, db: Option<&CardDatabase>) -> Result<DeckDetail, String> {
        let current = self
            .get(slug)?
            .ok_or_else(|| format!("Deck '{slug}' not found"))?;

        let copy_name = format!("{} copy", current.name);
        self.create(&copy_name, current.format, &current.text, db)
    }

    /// Deletes a deck.
    pub fn delete(&self, slug: &str) -> Result<(), String> {
        if !is_valid_slug(slug) {
            return Err(format!("Invalid slug: '{slug}'"));
        }

        let txt = self.decks_dir.join(format!("{slug}.txt"));
        let json = self.decks_dir.join(format!("{slug}.json"));

        if txt.exists() {
            std::fs::remove_file(&txt).map_err(|e| format!("Failed to delete txt: {e}"))?;
        }
        if json.exists() {
            std::fs::remove_file(&json).map_err(|e| format!("Failed to delete json: {e}"))?;
        }
        Ok(())
    }

    fn save_files(
        &self,
        slug: &str,
        name: &str,
        format: FormatKey,
        text: &str,
        db: Option<&CardDatabase>,
    ) -> Result<(), String> {
        let txt_path = self.decks_dir.join(format!("{slug}.txt"));
        let json_path = self.decks_dir.join(format!("{slug}.json"));

        // Validate to resolve cards for metadata
        let parsed = parse_decklist(text);
        let report = validate_deck(&parsed, format, db);

        let mut cards = Vec::new();
        for entry in &report.entries {
            cards.push(ResolvedCardRef {
                name: entry.typed_name.clone(),
                oracle_id: entry.oracle_id.clone(),
                printing_id: entry.printing_id.clone(),
                quantity: entry.quantity,
                section: entry.section,
            });
        }

        let metadata = DeckMetadata {
            name: name.to_string(),
            format,
            cards,
        };

        let json_bytes = serde_json::to_vec_pretty(&metadata)
            .map_err(|e| format!("Failed to serialize metadata: {e}"))?;

        write_atomic(&txt_path, text.as_bytes())?;
        write_atomic(&json_path, &json_bytes)?;

        Ok(())
    }
}

fn write_atomic(dest: &Path, content: &[u8]) -> Result<(), String> {
    let parent = dest
        .parent()
        .ok_or_else(|| "Destination has no parent directory".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("Failed to create parent directory: {e}"))?;

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = parent.join(format!(".tmp-{}-{}", std::process::id(), nanos));

    std::fs::write(&temp, content).map_err(|e| format!("Failed to write temp file: {e}"))?;

    std::fs::rename(&temp, dest).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("Failed to rename temp file to dest: {e}")
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn the_deck_list_validates_a_deck_again_only_when_it_changed() {
        let tmp = tempdir().expect("temp dir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");
        let store = DeckStore::new(tmp.path());
        store
            .create("Alpha", FormatKey::Freeform, "4 Test Bear\n", Some(&db))
            .expect("create alpha");
        store
            .create("Beta", FormatKey::Freeform, "2 Test Forest\n", Some(&db))
            .expect("create beta");

        let first = store.list(Some(&db)).expect("list");
        assert_eq!(store.validation_count(), 2);
        assert_eq!(first[0].card_count, 4);

        // Nothing changed, so nothing is validated again.
        assert_eq!(store.list(Some(&db)).expect("list"), first);
        assert_eq!(store.validation_count(), 2);

        // A changed deck is validated again, and only that deck.
        store
            .save(
                "alpha",
                None,
                FormatKey::Freeform,
                "3 Test Bear\n",
                Some(&db),
            )
            .expect("save");
        let changed = store.list(Some(&db)).expect("list");
        assert_eq!(store.validation_count(), 3);
        assert_eq!(changed[0].card_count, 3);

        // New card data can change any deck's problems, so every deck is validated again.
        db.set_meta("updated_at:oracle_cards", "2026-11-18T00:00:00Z")
            .expect("set");
        store.list(Some(&db)).expect("list");
        assert_eq!(store.validation_count(), 5);

        // A deleted deck leaves the list.
        store.delete("beta").expect("delete");
        let remaining = store.list(Some(&db)).expect("list");
        assert_eq!(remaining.len(), 1);
        assert_eq!(store.validation_count(), 5);
    }

    #[test]
    fn test_slug_validation() {
        assert!(is_valid_slug("mono-red-burn"));
        assert!(is_valid_slug("deck"));
        assert!(is_valid_slug("deck-2"));
        assert!(!is_valid_slug(""));
        assert!(!is_valid_slug("-deck"));
        assert!(!is_valid_slug("deck-"));
        assert!(!is_valid_slug("Deck"));
        assert!(!is_valid_slug("deck--2"));
        assert!(!is_valid_slug("../deck"));
    }

    #[test]
    fn test_deck_crud() {
        let tmp = tempdir().expect("temp dir");
        let store = DeckStore::new(tmp.path());

        // Create
        let d1 = store
            .create(
                "Synthetic Test",
                FormatKey::Modern,
                "4 Synthetic Bear\n5 Synthetic Goblin",
                None,
            )
            .expect("create deck");
        assert_eq!(d1.slug, "synthetic-test");
        assert_eq!(d1.name, "Synthetic Test");

        // Duplicate
        let d2 = store.duplicate("synthetic-test", None).expect("duplicate");
        assert_eq!(d2.name, "Synthetic Test copy");
        assert_eq!(d2.slug, "synthetic-test-copy");

        // Collision test
        let d3 = store
            .create(
                "Synthetic Test",
                FormatKey::Modern,
                "Synthetic Plains",
                None,
            )
            .expect("create another");
        assert_eq!(d3.slug, "synthetic-test-2");

        // Rename
        let d_renamed = store
            .rename(
                "synthetic-test-2",
                "New Name",
                FormatKey::Modern,
                "Synthetic Plains",
                None,
            )
            .expect("rename");
        assert_eq!(d_renamed.slug, "new-name");
        assert!(store.get("gruul-test-2").expect("get").is_none());
        assert!(store.get("new-name").expect("get").is_some());

        // Delete
        store.delete("new-name").expect("delete");
        assert!(store.get("new-name").expect("get").is_none());
    }
}

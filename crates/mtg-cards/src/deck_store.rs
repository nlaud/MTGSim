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
pub struct DeckFaceCard {
    pub name: String,
    pub printing_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DeckSummary {
    pub slug: String,
    pub name: String,
    pub format: FormatKey,
    pub face_card: Option<DeckFaceCard>,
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

struct CachedSummary {
    text: String,
    meta: String,
    data_stamp: String,
    summary: DeckSummary,
}

pub struct DeckStore {
    decks_dir: PathBuf,
    summaries: Mutex<HashMap<String, CachedSummary>>,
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

        cache.retain(|slug, _| seen.contains(slug));

        summaries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(summaries)
    }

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
        let face_card = report.entries.first().map(|entry| DeckFaceCard {
            name: entry
                .resolved_name
                .clone()
                .unwrap_or_else(|| entry.typed_name.clone()),
            printing_id: entry.printing_id.clone(),
        });
        DeckSummary {
            slug: slug.to_string(),
            name,
            format,
            face_card,
            card_count,
            problem_count,
            is_legal: problem_count == 0,
        }
    }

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

    pub fn duplicate(&self, slug: &str, db: Option<&CardDatabase>) -> Result<DeckDetail, String> {
        let current = self
            .get(slug)?
            .ok_or_else(|| format!("Deck '{slug}' not found"))?;

        let copy_name = format!("{} copy", current.name);
        self.create(&copy_name, current.format, &current.text, db)
    }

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

        assert_eq!(store.list(Some(&db)).expect("list"), first);
        assert_eq!(store.validation_count(), 2);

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

        db.set_meta("updated_at:oracle_cards", "2026-11-18T00:00:00Z")
            .expect("set");
        store.list(Some(&db)).expect("list");
        assert_eq!(store.validation_count(), 5);

        store.delete("beta").expect("delete");
        let remaining = store.list(Some(&db)).expect("list");
        assert_eq!(remaining.len(), 1);
        assert_eq!(store.validation_count(), 5);
    }

    #[test]
    fn the_face_card_of_a_deck_is_the_first_card_of_its_list() {
        let tmp = tempdir().expect("temp dir");
        let store = DeckStore::new(tmp.path());
        store
            .create(
                "Alpha",
                FormatKey::Freeform,
                "2 Synthetic Goblin
4 Synthetic Bear
",
                None,
            )
            .expect("create alpha");
        store
            .create("Empty", FormatKey::Freeform, "", None)
            .expect("create empty");

        let decks = store.list(None).expect("list");
        let alpha = decks.iter().find(|d| d.slug == "alpha").expect("alpha");
        let face = alpha.face_card.as_ref().expect("a face card");
        assert_eq!(face.name, "Synthetic Goblin");
        assert_eq!(face.printing_id, None);
        let empty = decks.iter().find(|d| d.slug == "empty").expect("empty");
        assert_eq!(empty.face_card, None);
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

        let d2 = store.duplicate("synthetic-test", None).expect("duplicate");
        assert_eq!(d2.name, "Synthetic Test copy");
        assert_eq!(d2.slug, "synthetic-test-copy");

        let d3 = store
            .create(
                "Synthetic Test",
                FormatKey::Modern,
                "Synthetic Plains",
                None,
            )
            .expect("create another");
        assert_eq!(d3.slug, "synthetic-test-2");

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

        store.delete("new-name").expect("delete");
        assert!(store.get("new-name").expect("get").is_none());
    }
}

//! Deck loading and card catalog creation.

use mtg_cards::db::CardDatabase;
use mtg_cards::deck_store::DeckMetadata;
use mtg_cards::decklist::{DeckSection, parse_decklist};
use mtg_core::catalog::{CardCatalog, SimpleCatalog};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

/// A loaded deck with its display name and ordered list of card oracle IDs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedDeck {
    pub name: String,
    /// The main deck, one entry per card.
    pub cards: Vec<String>,
    /// The commanders, which start in the command zone and are not part of the main deck.
    pub commanders: Vec<String>,
    /// The companion, which starts outside the game.
    pub companion: Option<String>,
}

impl LoadedDeck {
    /// What one seat brings to a game.
    pub fn seat_deck(&self) -> mtg_core::SeatDeck {
        mtg_core::SeatDeck {
            main: self.cards.clone(),
            commanders: self.commanders.clone(),
            commander_colors: Vec::new(),
            companion: self.companion.clone(),
            sideboard: Vec::new(),
            stickers: Vec::new(),
            circled: Vec::new(),
        }
    }

    /// Every card of the deck, once per copy, including commanders and companion.
    pub fn all_cards(&self) -> impl Iterator<Item = &String> {
        self.cards
            .iter()
            .chain(self.commanders.iter())
            .chain(self.companion.iter())
    }
}

/// The cards of a deck file by section.
#[derive(Default)]
struct Sections {
    cards: Vec<String>,
    commanders: Vec<String>,
    companion: Option<String>,
}

impl Sections {
    fn add(&mut self, section: DeckSection, oracle_id: String, quantity: u32) {
        match section {
            DeckSection::Deck => self
                .cards
                .extend(std::iter::repeat_n(oracle_id, quantity as usize)),
            DeckSection::Commander => self
                .commanders
                .extend(std::iter::repeat_n(oracle_id, quantity as usize)),
            DeckSection::Companion => self.companion = Some(oracle_id),
            DeckSection::Sideboard => {}
        }
    }
}

/// Builds a catalog of the given card oracle IDs from the card database.
pub fn build_catalog(
    db: &CardDatabase,
    card_ids: &BTreeSet<String>,
) -> Result<SimpleCatalog, String> {
    let mut catalog = SimpleCatalog::new();
    let card_ids = db
        .with_related_cards(card_ids)
        .map_err(|e| format!("Card lookup failed for {}: {e}", card_ids.len()))?;
    for id in &card_ids {
        let (def, _status) = db
            .get_or_parse_card_def(id)
            .map_err(|e| format!("Card lookup failed for {id}: {e}"))?;
        catalog.add(def);
    }
    Ok(catalog)
}

/// Builds a shared CardCatalog Arc from loaded decks and database.
pub fn build_catalog_for_decks(
    db: &CardDatabase,
    decks: &[LoadedDeck],
) -> Result<Arc<dyn CardCatalog>, String> {
    let mut ids = BTreeSet::new();
    for deck in decks {
        for card_id in deck.all_cards() {
            ids.insert(card_id.clone());
        }
    }
    let catalog = build_catalog(db, &ids)?;
    Ok(Arc::new(catalog))
}

/// Loads a deck from a slug in `data_dir/decks` or a path to a `.txt`/`.json` file.
///
/// Refuses any deck that contains unsupported cards according to `engine_supports`
/// and implementation status, listing each card name and the reason.
pub fn load_deck(source: &str, data_dir: &Path, db: &CardDatabase) -> Result<LoadedDeck, String> {
    let path = Path::new(source);

    let (name, sections) = if path.exists() {
        if source.ends_with(".json") {
            load_from_json_path(path, db)?
        } else {
            load_from_text_path(path, db)?
        }
    } else {
        // Try slug in data_dir/decks
        let decks_dir = data_dir.join("decks");
        let json_path = decks_dir.join(format!("{source}.json"));
        let txt_path = decks_dir.join(format!("{source}.txt"));

        if json_path.exists() {
            load_from_json_path(&json_path, db)?
        } else if txt_path.exists() {
            load_from_text_path(&txt_path, db)?
        } else {
            return Err(format!(
                "Deck '{source}' not found (checked '{json_path:?}' and '{txt_path:?}')"
            ));
        }
    };

    let Sections {
        cards,
        commanders,
        companion,
    } = sections;
    if cards.is_empty() {
        return Err(format!("Deck '{name}' has no main deck cards"));
    }

    // Validate that every card in the deck is supported by the engine
    let mut unsupported = Vec::new();
    let unique_cards: BTreeSet<String> = cards
        .iter()
        .chain(commanders.iter())
        .chain(companion.iter())
        .cloned()
        .collect();

    for oracle_id in unique_cards {
        match db.get_or_parse_card_def(&oracle_id) {
            Ok((def, status)) => {
                let mut card_err = None;
                for face in &def.faces {
                    if let Err(e) = mtg_core::support::engine_supports(face) {
                        card_err = Some(e.to_string());
                        break;
                    }
                }
                if let Some(err) = card_err {
                    unsupported.push((def.name.clone(), err));
                } else if let mtg_cards::SupportStatus::Unimplemented(reason)
                | mtg_cards::SupportStatus::NotPlanned(reason) = status
                {
                    unsupported.push((def.name.clone(), reason));
                }
            }
            Err(e) => {
                unsupported.push((oracle_id.clone(), e.to_string()));
            }
        }
    }

    if !unsupported.is_empty() {
        let details: Vec<String> = unsupported
            .iter()
            .map(|(cname, reason)| format!("- {cname}: {reason}"))
            .collect();
        return Err(format!(
            "Deck '{name}' contains unsupported cards:\n{}",
            details.join("\n")
        ));
    }

    Ok(LoadedDeck {
        name,
        cards,
        commanders,
        companion,
    })
}

fn load_from_json_path(path: &Path, db: &CardDatabase) -> Result<(String, Sections), String> {
    let json_text =
        std::fs::read_to_string(path).map_err(|e| format!("Failed to read {path:?}: {e}"))?;
    let meta: DeckMetadata = serde_json::from_str(&json_text)
        .map_err(|e| format!("Failed to parse deck metadata {path:?}: {e}"))?;

    let mut sections = Sections::default();
    for entry in &meta.cards {
        if entry.section == DeckSection::Sideboard {
            continue;
        }
        let oracle_id = if let Some(oid) = &entry.oracle_id {
            oid.clone()
        } else {
            let found = db
                .find_by_name(&entry.name)
                .map_err(|e| format!("Database error searching for '{}': {e}", entry.name))?;
            let first = found.first().ok_or_else(|| {
                format!("Card '{}' in deck '{}' not found", entry.name, meta.name)
            })?;
            first.clone()
        };

        sections.add(entry.section, oracle_id, entry.quantity);
    }

    Ok((meta.name, sections))
}

fn load_from_text_path(path: &Path, db: &CardDatabase) -> Result<(String, Sections), String> {
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("Failed to read {path:?}: {e}"))?;
    let parsed = parse_decklist(&text);

    let deck_name = parsed.suggested_name.unwrap_or_else(|| {
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("deck")
            .to_string()
    });

    let mut sections = Sections::default();
    for entry in &parsed.entries {
        if entry.section == DeckSection::Sideboard {
            continue;
        }
        let found = db
            .find_by_name(&entry.name)
            .map_err(|e| format!("Database error searching for '{}': {e}", entry.name))?;
        let first = found
            .first()
            .ok_or_else(|| format!("Card '{}' in deck '{deck_name}' not found", entry.name))?;

        sections.add(entry.section, first.clone(), entry.quantity);
    }

    Ok((deck_name, sections))
}

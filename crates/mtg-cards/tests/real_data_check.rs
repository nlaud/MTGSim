use mtg_cards::CardDatabase;
use std::path::{Path, PathBuf};

#[test]
#[ignore = "requires real Scryfall cache in .cache/cards.sqlite"]
fn test_real_cards_in_cache() {
    let db_path = if Path::new(".cache/cards.sqlite").exists() {
        PathBuf::from(".cache/cards.sqlite")
    } else if Path::new("../../.cache/cards.sqlite").exists() {
        PathBuf::from("../../.cache/cards.sqlite")
    } else {
        panic!("Real card database not found; run cargo xtask cards-update first.");
    };

    let db = CardDatabase::open(&db_path).expect("Failed to open card database");

    // Basic land: Plains
    let plains_ids = db.find_by_name("Plains").expect("Plains lookup failed");
    assert!(!plains_ids.is_empty(), "Plains should exist in card data");
    let plains = db
        .get_card(&plains_ids[0])
        .expect("Fetch Plains")
        .expect("Plains detail");
    assert_eq!(plains.name, "Plains");
    assert!(!plains.faces.is_empty());

    // Split card: Fire // Ice
    let split_ids = db
        .find_by_name("Fire // Ice")
        .expect("Fire // Ice lookup failed");
    assert!(!split_ids.is_empty(), "Fire // Ice should exist");
    let split = db
        .get_card(&split_ids[0])
        .expect("Fetch Fire // Ice")
        .expect("Fire // Ice detail");
    assert_eq!(split.layout, "split");
    assert_eq!(split.faces.len(), 2);

    // Two-sided card: Delver of Secrets // Insectile Aberration
    let dfc_ids = db
        .find_by_name("Delver of Secrets // Insectile Aberration")
        .expect("Delver lookup failed");
    assert!(!dfc_ids.is_empty(), "Delver of Secrets should exist");
    let dfc = db
        .get_card(&dfc_ids[0])
        .expect("Fetch Delver")
        .expect("Delver detail");
    assert_eq!(dfc.faces.len(), 2);
}

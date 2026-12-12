//! Token art lookup over invented card data.

use mtg_cards::CardDatabase;
use mtg_core::TokenDef;
use mtg_ir::KeywordId;
use mtg_ir::card_type::CardType;
use mtg_ir::mana::Color;
use serde_json::json;

fn token_card(
    id: &str,
    oracle_id: &str,
    power: &str,
    text: &str,
    released: &str,
) -> serde_json::Value {
    json!({
        "id": id,
        "oracle_id": oracle_id,
        "name": "Wombat",
        "layout": "token",
        "mana_cost": "",
        "cmc": 0.0,
        "type_line": "Token Creature \u{2014} Wombat",
        "oracle_text": text,
        "power": power,
        "toughness": "2",
        "colors": ["G"],
        "set": "tst",
        "collector_number": "1",
        "lang": "en",
        "released_at": released,
        "image_status": "highres_scan",
        "image_uris": { "art_crop": format!("https://example.test/{id}.jpg") }
    })
}

fn wombat(power: i32, keywords: Vec<KeywordId>, source: Option<&str>) -> TokenDef {
    TokenDef {
        name: "Wombat token".to_string(),
        card_types: vec![CardType::Creature],
        supertypes: vec![],
        subtypes: vec!["Wombat".to_string()],
        colors: vec![Color::Green],
        power: Some(power),
        toughness: Some(2),
        keywords,
        abilities: vec![],
        mana_cost: None,
        enchant: None,
        source: source.map(str::to_string),
        copy_art: None,
        back: None,
        room: None,
        interchangeable_key: None,
        granter: None,
    }
}

fn database() -> (tempfile::TempDir, CardDatabase) {
    let dir = tempfile::tempdir().expect("temp dir");
    let db = CardDatabase::open(&dir.path().join("cards.sqlite")).expect("open database");
    // Two vanilla 2/2 Wombat token cards and one 2/2 Wombat with a keyword.
    db.insert_card_json(&token_card("p-plain-a", "o-plain-a", "2", "", "2020-01-01"))
        .expect("insert");
    db.insert_card_json(&token_card("p-plain-b", "o-plain-b", "2", "", "2024-01-01"))
        .expect("insert");
    db.insert_card_json(&token_card(
        "p-trample",
        "o-trample",
        "2",
        "Trample",
        "2022-01-01",
    ))
    .expect("insert");
    // A card that makes the second plain Wombat.
    db.insert_card_json(&json!({
        "id": "p-maker",
        "oracle_id": "o-maker",
        "name": "Invented Wombat Maker",
        "layout": "normal",
        "mana_cost": "{1}{G}",
        "cmc": 2.0,
        "type_line": "Sorcery",
        "oracle_text": "Make a wombat.",
        "colors": ["G"],
        "set": "tst",
        "collector_number": "2",
        "lang": "en",
        "released_at": "2024-01-01",
        "image_status": "highres_scan",
        "all_parts": [
            { "component": "combo_piece", "id": "p-maker", "name": "Invented Wombat Maker" },
            { "component": "token", "id": "p-plain-b", "name": "Wombat" }
        ]
    }))
    .expect("insert");
    (dir, db)
}

#[test]
fn the_creating_card_picks_the_token_it_lists() {
    let (_dir, db) = database();
    let found = db
        .find_token_printing(&wombat(2, vec![], Some("o-maker")))
        .expect("lookup");
    assert_eq!(found.as_deref(), Some("p-plain-b"));
}

#[test]
fn a_token_without_a_source_matches_by_characteristics() {
    let (_dir, db) = database();
    let plain = db
        .find_token_printing(&wombat(2, vec![], None))
        .expect("lookup");
    assert_eq!(plain.as_deref(), Some("p-plain-a"));
    let trample = db
        .find_token_printing(&wombat(2, vec![KeywordId::Trample], None))
        .expect("lookup");
    assert_eq!(trample.as_deref(), Some("p-trample"));
}

#[test]
fn a_token_with_other_characteristics_has_no_art() {
    let (_dir, db) = database();
    assert_eq!(
        db.find_token_printing(&wombat(5, vec![], None))
            .expect("lookup"),
        None
    );
}

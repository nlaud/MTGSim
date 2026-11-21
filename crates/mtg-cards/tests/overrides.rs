use mtg_cards::db::CardDatabase;
use mtg_cards::support::SupportStatus;
use tempfile::tempdir;

#[test]
fn test_card_database_uses_override_when_parser_fails() {
    let tmp = tempdir().expect("temp dir");
    let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");

    let card_json = serde_json::json!({
        "id": "print-override-1",
        "oracle_id": "00000000-0000-0000-0000-000000000001",
        "name": "Synthetic Override Bear",
        "layout": "normal",
        "mana_cost": "{1}{G}",
        "cmc": 2.0,
        "type_line": "Creature - Bear",
        "oracle_text": "This synthetic sentence is completely unparseable by the engine.",
        "power": "2",
        "toughness": "2",
        "legalities": { "modern": "legal" },
        "set": "tst",
        "collector_number": "1",
    });

    db.insert_card_json(&card_json).expect("insert card");

    let (face, status) = db
        .get_or_parse_card("00000000-0000-0000-0000-000000000001")
        .expect("get or parse card");

    assert_eq!(face.name, "Synthetic Override Bear");
    assert_eq!(face.card_types, vec![mtg_ir::CardType::Creature]);
    assert_eq!(face.subtypes, vec!["Bear".to_string()]);
    assert_eq!(face.power, Some(2));
    assert_eq!(face.toughness, Some(2));

    // Support status says the card uses an override
    assert!(status.uses_override());
    match status {
        SupportStatus::Partial(reason) => {
            assert!(
                reason.to_lowercase().contains("override"),
                "expected reason to say card uses override, got: {reason}"
            );
        }
        other => panic!("expected SupportStatus::Partial with override reason, got {other:?}"),
    }
}

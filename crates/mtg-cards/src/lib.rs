pub mod bulk;
pub mod commander_deck;
pub mod db;
pub mod deck_store;
pub mod decklist;
pub mod format;
pub mod names;
pub mod overrides;
pub mod scryfall;
pub mod snapshot;
pub mod support;
pub mod validate;

pub use bulk::{BulkImportSummary, BulkImporter};
pub use commander_deck::{get_basic_land_types, is_eligible_commander};
pub use db::{
    CardDatabase, CardDetail, CardFace, CardFaceRecord, CardNameSearchResult, CardRuling,
    DbCatalog, SCHEMA_VERSION,
};
pub use deck_store::{
    DeckDetail, DeckFaceCard, DeckMetadata, DeckStore, DeckSummary, ResolvedCardRef,
};
pub use decklist::{DeckSection, DecklistEntry, LineError, ParsedDecklist, parse_decklist};
pub use format::{CommanderDeckRules, DeckRules, Format, FormatInfo, FormatKey, card_copy_limit};
pub use names::{fold_name, is_ignored_layout};
pub use overrides::{get_override, has_override, load_overrides};
pub use scryfall::{BulkDataItem, DownloadProgress, ScryfallClient, UpdatePhase};
pub use snapshot::{compute_ir_snapshot, implemented_card_defs};
pub use support::{SupportStatus, evaluate_support_status};
pub use validate::{
    DeckChecks, ResolvedDeckEntry, ValidationProblem, ValidationReport, ValidationTotals,
    validate_deck, validate_deck_with,
};

#[cfg(test)]
mod tests {
    use super::*;
    use fake_scryfall::FakeScryfallServer;
    use tempfile::tempdir;

    #[tokio::test(flavor = "multi_thread")]
    async fn test_bulk_import_from_fake_scryfall() {
        let fake_server = FakeScryfallServer::start(0)
            .await
            .expect("start fake server");
        let base_url = fake_server.base_url();

        let tmp = tempdir().expect("temp dir");
        let db_path = tmp.path().join("cards.sqlite");
        let db = CardDatabase::open(&db_path).expect("open db");

        let client = ScryfallClient::new(Some(&base_url));
        let importer = BulkImporter::new(&client, &db, tmp.path());

        let summary1 = importer.update(|_| {}).expect("first import");
        assert_eq!(summary1.files_downloaded, 3);
        assert!(summary1.cards > 0);
        assert!(summary1.printings > 0);

        let bear_ids = db.find_by_name("Synthetic Bear").expect("find bear");
        assert_eq!(bear_ids.len(), 1);
        let bear = db
            .get_card(&bear_ids[0])
            .expect("get bear")
            .expect("bear detail");
        assert_eq!(bear.name, "Synthetic Bear");
        assert_eq!(bear.faces.len(), 1);
        assert_eq!(bear.rulings.len(), 1);

        let split_ids = db
            .find_by_name("Synthetic Fire // Synthetic Ice")
            .expect("find split");
        assert_eq!(split_ids.len(), 1);
        let split_by_face = db.find_by_name("Synthetic Ice").expect("find split face");
        assert_eq!(split_by_face, split_ids);

        let summary2 = importer.update(|_| {}).expect("second import");
        assert_eq!(summary2.files_downloaded, 0);

        fake_server.set_updated_at("2026-11-17T00:00:00Z");
        let summary3 = importer.update(|_| {}).expect("third import");
        assert_eq!(summary3.files_downloaded, 3);
    }

    fn synthetic_card(
        printing_id: &str,
        name: &str,
        layout: &str,
        faces: Option<serde_json::Value>,
    ) -> serde_json::Value {
        let mut card = serde_json::json!({
            "id": printing_id,
            "oracle_id": "oracle-twin",
            "name": name,
            "layout": layout,
            "cmc": 2.0,
            "legalities": { "modern": "legal" },
            "set": "tst",
            "collector_number": printing_id,
        });
        match faces {
            Some(faces) => card["card_faces"] = faces,
            None => {
                card["mana_cost"] = "{1}{G}".into();
                card["type_line"] = "Creature - Synthetic".into();
                card["oracle_text"] = "Synthetic text.".into();
                card["image_uris"] =
                    serde_json::json!({ "grid": "https://cards.scryfall.io/grid/front/a.webp" });
            }
        }
        card
    }

    fn twin_face(art: &str) -> serde_json::Value {
        serde_json::json!({
            "name": "Synthetic Twin",
            "mana_cost": "{1}{G}",
            "type_line": "Creature - Synthetic",
            "oracle_text": "Synthetic text.",
            "image_uris": { "grid": format!("https://cards.scryfall.io/grid/front/{art}.webp") },
        })
    }

    #[test]
    fn a_set_and_number_lookup_uses_the_index_in_any_letter_case() {
        let tmp = tempdir().expect("temp dir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");
        let card = synthetic_card("Ab12", "Synthetic Twin", "normal", None);
        {
            let conn = db.conn.lock().expect("lock");
            db::insert_card(&conn, &card).expect("insert card");
            db::insert_printing(&conn, &card).expect("insert printing");
            let plan: Vec<String> = conn
                .prepare(&format!("EXPLAIN QUERY PLAN {}", db::SET_NUMBER_QUERY))
                .expect("plan")
                .query_map(["tst", "ab12"], |row| row.get(3))
                .expect("rows")
                .collect::<Result<_, _>>()
                .expect("plan rows");
            assert!(
                plan.iter()
                    .any(|step| step.contains("USING INDEX idx_printings_set_num_folded")),
                "the lookup must use the index, not scan every printing: {plan:?}"
            );
        }
        let found = db.find_by_set_number("TST", "aB12").expect("lookup");
        assert_eq!(found, Some(("oracle-twin".to_string(), "Ab12".to_string())));
    }

    #[test]
    fn a_checkpoint_empties_the_write_ahead_log() {
        let tmp = tempdir().expect("temp dir");
        let path = tmp.path().join("cards.sqlite");
        let db = CardDatabase::open(&path).expect("open db");
        let card = synthetic_card("p1", "Synthetic Twin", "normal", None);
        {
            let conn = db.conn.lock().expect("lock");
            db::insert_card(&conn, &card).expect("insert card");
        }
        let wal = tmp.path().join("cards.sqlite-wal");
        assert!(std::fs::metadata(&wal).expect("wal").len() > 0);
        db.checkpoint();
        assert_eq!(std::fs::metadata(&wal).expect("wal").len(), 0);
        assert!(db.get_card("oracle-twin").expect("get").is_some());
    }

    #[test]
    fn the_data_stamp_changes_when_the_card_data_changes() {
        let tmp = tempdir().expect("temp dir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");
        let before = db.data_stamp();
        assert_eq!(db.data_stamp(), before);
        db.set_meta("updated_at:oracle_cards", "2026-11-18T00:00:00Z")
            .expect("set");
        assert_ne!(db.data_stamp(), before);
    }

    #[test]
    fn a_reversible_printing_does_not_change_the_card() {
        let tmp = tempdir().expect("temp dir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");
        let normal = synthetic_card("p-normal", "Synthetic Twin", "normal", None);
        let mut reversible = synthetic_card(
            "p-reversible",
            "Synthetic Twin // Synthetic Twin",
            "reversible_card",
            Some(serde_json::json!([twin_face("left"), twin_face("right")])),
        );
        reversible
            .as_object_mut()
            .expect("object")
            .remove("oracle_id");
        reversible["card_faces"][0]["oracle_id"] = "oracle-twin".into();

        {
            let conn = db.conn.lock().expect("lock");
            db::insert_card(&conn, &normal).expect("insert card");
            db::insert_printing(&conn, &normal).expect("insert normal printing");
            db::insert_printing(&conn, &reversible).expect("insert reversible printing");
        }

        let card = db.get_card("oracle-twin").expect("get").expect("card");
        assert_eq!(card.name, "Synthetic Twin");
        assert_eq!(card.layout, "normal");
        assert_eq!(card.faces.len(), 1);
        let stored: String = db
            .conn
            .lock()
            .expect("lock")
            .query_row(
                "SELECT image_uris FROM printings WHERE printing_id = 'p-reversible'",
                [],
                |row| row.get(0),
            )
            .expect("printing");
        let images: serde_json::Value = serde_json::from_str(&stored).expect("json");
        let face_keys: Vec<&String> = images.as_object().expect("map").keys().collect();
        assert_eq!(face_keys, ["0"]);
        assert!(stored.contains("/left.webp"));
    }

    #[test]
    fn a_card_whose_faces_are_the_same_card_has_one_face() {
        let tmp = tempdir().expect("temp dir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");
        let twin = synthetic_card(
            "p-twin",
            "Synthetic Twin // Synthetic Twin",
            "reversible_card",
            Some(serde_json::json!([twin_face("left"), twin_face("right")])),
        );
        db.insert_card_json(&twin).expect("insert");

        let card = db.get_card("oracle-twin").expect("get").expect("card");
        assert_eq!(card.name, "Synthetic Twin");
        assert_eq!(card.type_line, "Creature - Synthetic");
        assert_eq!(card.faces.len(), 1);
        assert_eq!(card.faces[0].name, "Synthetic Twin");
        assert_eq!(
            db.find_by_name("Synthetic Twin").expect("find"),
            ["oracle-twin"]
        );
        assert_eq!(
            db.find_by_name("Synthetic Twin // Synthetic Twin")
                .expect("find"),
            ["oracle-twin"]
        );

        db.insert_card_json(&twin).expect("insert again");
        let card = db.get_card("oracle-twin").expect("get").expect("card");
        assert_eq!(card.faces.len(), 1);
    }

    #[test]
    fn a_name_that_two_cards_share_means_the_card_that_a_deck_can_hold() {
        let tmp = tempdir().expect("temp dir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");
        let card = |id: &str, name: &str, status: &str| {
            let mut card = synthetic_card(&format!("p-{id}"), name, "normal", None);
            card["oracle_id"] = serde_json::json!(format!("oracle-{id}"));
            card["legalities"] = serde_json::json!({ "modern": status, "vintage": "not_legal" });
            card
        };
        for (id, name, status) in [
            ("played", "Synthetic Herring", "legal"),
            ("playtest", "Synthetic Herring", "not_legal"),
            ("plain", "Synthetic Cafe", "legal"),
            ("accent", "Synthetic Caf\u{e9}", "legal"),
            ("first", "Synthetic Double", "legal"),
            ("second", "Synthetic Double", "banned"),
        ] {
            db.insert_card_json(&card(id, name, status))
                .expect("insert");
        }
        let find = |name: &str| db.find_by_name(name).expect("find");
        assert_eq!(find("synthetic herring"), ["oracle-played"]);
        assert_eq!(find("Synthetic Cafe"), ["oracle-plain"]);
        assert_eq!(find("Synthetic Caf\u{e9}"), ["oracle-accent"]);
        assert_eq!(find("Synthetic Double").len(), 2);
    }

    #[test]
    fn a_face_keeps_its_own_defense_and_loyalty() {
        let db = CardDatabase::open_in_memory().expect("open db");
        let siege = serde_json::json!({
            "id": "print-siege",
            "oracle_id": "oracle-siege",
            "name": "Synthetic Rampart // Synthetic Regent",
            "layout": "transform",
            "type_line": "Battle - Siege // Legendary Planeswalker - Synth",
            "legalities": { "modern": "legal" },
            "card_faces": [
                {
                    "name": "Synthetic Rampart",
                    "mana_cost": "{1}{W}",
                    "type_line": "Battle - Siege",
                    "oracle_text": "When Synthetic Rampart enters, draw a card.",
                    "defense": "5"
                },
                {
                    "name": "Synthetic Regent",
                    "mana_cost": "",
                    "type_line": "Legendary Planeswalker - Synth",
                    "oracle_text": "+1: You gain 2 life.",
                    "loyalty": "3"
                }
            ]
        });
        db.insert_card_json(&siege).expect("insert");
        let (def, status) = db.get_or_parse_card_def("oracle-siege").expect("parse");
        assert_eq!(status, SupportStatus::Implemented);
        assert_eq!(def.faces[0].defense, Some(5));
        assert_eq!(def.faces[1].loyalty, Some(3));
    }

    #[test]
    fn a_face_without_a_mana_cost_has_the_colors_of_its_indicator() {
        use mtg_ir::Color;
        let db = CardDatabase::open_in_memory().expect("open db");
        db.insert_card_json(&serde_json::json!({
            "id": "print-moon",
            "oracle_id": "oracle-moon",
            "name": "Synthetic Dusk // Synthetic Moon",
            "layout": "transform",
            "type_line": "Creature - Human // Creature - Werewolf",
            "legalities": { "modern": "legal" },
            "card_faces": [
                {
                    "name": "Synthetic Dusk",
                    "mana_cost": "{1}{W}",
                    "type_line": "Creature - Human",
                    "power": "2",
                    "toughness": "2"
                },
                {
                    "name": "Synthetic Moon",
                    "mana_cost": "",
                    "color_indicator": ["R", "G"],
                    "type_line": "Creature - Werewolf",
                    "power": "4",
                    "toughness": "4"
                }
            ]
        }))
        .expect("insert");
        db.insert_card_json(&serde_json::json!({
            "id": "print-tide",
            "oracle_id": "oracle-tide",
            "name": "Synthetic Tide",
            "layout": "normal",
            "mana_cost": "",
            "color_indicator": ["U"],
            "type_line": "Sorcery",
            "oracle_text": "Draw a card.",
            "legalities": { "modern": "legal" }
        }))
        .expect("insert");
        let (moon, _) = db.get_or_parse_card_def("oracle-moon").expect("parse");
        assert_eq!(moon.faces[0].colors(), vec![Color::White]);
        assert_eq!(moon.faces[1].colors(), vec![Color::Red, Color::Green]);
        for _ in 0..2 {
            let (tide, status) = db.get_or_parse_card_def("oracle-tide").expect("parse");
            assert_eq!(status, SupportStatus::Implemented);
            assert_eq!(tide.face.colors(), vec![Color::Blue]);
        }
    }

    #[test]
    fn a_card_that_ventures_brings_its_dungeons_into_the_catalog() {
        let db = CardDatabase::open_in_memory().expect("open db");
        let insert = |id: &str, type_line: &str, text: &str| {
            db.insert_card_json(&serde_json::json!({
                "id": format!("print-{id}"),
                "oracle_id": id,
                "name": format!("Synthetic {id}"),
                "layout": "normal",
                "type_line": type_line,
                "oracle_text": text,
                "legalities": { "modern": "legal" }
            }))
            .expect("insert");
        };
        let rooms = "Synthetic Door: You gain 1 life.\nSynthetic Cellar: You gain 2 life.";
        insert("map", "Artifact", "{T}: Venture into the dungeon.");
        insert("torch", "Artifact", "{T}: You gain 1 life.");
        insert("scout", "Artifact", "{T}: You take the initiative.");
        insert("crypt", "Dungeon", rooms);
        insert("maze", "Dungeon", rooms);
        insert("deep", "Dungeon \u{2014} Undercity", rooms);
        insert("host", "Legendary Planeswalker \u{2014} Dungeon Host", "");

        let related = |id: &str| {
            let deck = std::collections::BTreeSet::from([id.to_string()]);
            let all = db.with_related_cards(&deck).expect("related cards");
            all.difference(&deck).cloned().collect::<Vec<_>>()
        };
        assert_eq!(related("map"), ["crypt", "maze"]);
        assert_eq!(related("scout"), ["deep"]);
        assert!(related("torch").is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_old_import_version_rebuilds_from_the_cache_and_keeps_the_dates() {
        let fake_server = FakeScryfallServer::start(0)
            .await
            .expect("start fake server");
        let tmp = tempdir().expect("temp dir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");
        let client = ScryfallClient::new(Some(&fake_server.base_url()));
        let importer = BulkImporter::new(&client, &db, tmp.path());
        importer.update(|_| {}).expect("import");
        assert!(!importer.needs_local_rebuild());

        let oracle_date = db.get_meta("updated_at:oracle_cards").expect("meta");
        db.set_meta("schema_version", &(SCHEMA_VERSION - 1).to_string())
            .expect("set old schema");
        assert!(importer.needs_local_rebuild());

        importer.rebuild_from_local().expect("rebuild");
        assert!(!importer.needs_local_rebuild());
        assert_eq!(
            db.get_meta("updated_at:oracle_cards").expect("meta"),
            oracle_date
        );
        assert_eq!(db.find_by_name("Synthetic Bear").expect("find").len(), 1);
        assert_eq!(importer.update(|_| {}).expect("update").files_downloaded, 0);
    }

    fn quick_stall_client(base_url: &str) -> ScryfallClient {
        ScryfallClient::new(Some(base_url)).with_stall_timeout(
            std::time::Duration::from_millis(1000),
            std::time::Duration::from_millis(10),
        )
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_stalled_download_resumes_where_it_stopped() {
        let fake_server = FakeScryfallServer::start(0)
            .await
            .expect("start fake server");
        fake_server.stall_bulk_file("default_cards.jsonl.gz", 200, 1);

        let tmp = tempdir().expect("temp dir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");
        let client = quick_stall_client(&fake_server.base_url());
        let (thread_db, cache) = (db.clone(), tmp.path().to_path_buf());

        let (summary, phases) = tokio::task::spawn_blocking(move || {
            let progress = std::sync::Mutex::new(Vec::new());
            let importer = BulkImporter::new(&client, &thread_db, &cache);
            let result = importer.update(|p| progress.lock().expect("lock").push(p.phase));
            (result, progress.into_inner().expect("progress"))
        })
        .await
        .expect("join");
        assert_eq!(summary.expect("update").files_downloaded, 3);
        let default_requests: Vec<usize> = fake_server
            .bulk_requests()
            .into_iter()
            .filter(|(file, _)| file == "default_cards.jsonl.gz")
            .map(|(_, start)| start)
            .collect();
        assert_eq!(default_requests, [0, 200]);
        assert_eq!(db.find_by_name("Synthetic Bear").expect("find").len(), 1);
        assert_eq!(phases.last(), Some(&UpdatePhase::Importing));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_download_that_keeps_stalling_fails_and_keeps_the_earlier_data() {
        let fake_server = FakeScryfallServer::start(0)
            .await
            .expect("start fake server");
        let tmp = tempdir().expect("temp dir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");
        let client = quick_stall_client(&fake_server.base_url());
        let cache = tmp.path().to_path_buf();

        let first = {
            let (client, db, cache) = (client.clone(), db.clone(), cache.clone());
            tokio::task::spawn_blocking(move || {
                BulkImporter::new(&client, &db, &cache).update(|_| {})
            })
            .await
            .expect("join")
        };
        first.expect("first update");

        fake_server.set_updated_at("2026-11-17T00:00:00Z");
        fake_server.stall_bulk_file("default_cards.jsonl.gz", 100, 100);
        let second = {
            let (client, db, cache) = (client.clone(), db.clone(), cache.clone());
            tokio::task::spawn_blocking(move || {
                BulkImporter::new(&client, &db, &cache).update(|_| {})
            })
            .await
            .expect("join")
        };
        let err = second.expect_err("the update must fail");
        assert!(err.contains("did not resume after 3 tries"), "{err}");
        assert!(err.contains("no data arrived"), "{err}");

        let tries = fake_server
            .bulk_requests()
            .into_iter()
            .filter(|(file, _)| file == "default_cards.jsonl.gz")
            .count();
        assert_eq!(tries, 1 + 4);
        assert_eq!(db.find_by_name("Synthetic Bear").expect("find").len(), 1);
        let leftovers: Vec<_> = std::fs::read_dir(cache.join("bulk"))
            .expect("bulk dir")
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with(".tmp-"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn reads_do_not_wait_for_a_running_write() {
        let tmp = tempdir().expect("temp dir");
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite")).expect("open db");
        db.set_meta("probe", "before").expect("set");

        let writer = db.conn.lock().expect("lock writer");
        writer.execute_batch("BEGIN IMMEDIATE").expect("begin");
        writer
            .execute("UPDATE meta SET value = 'during' WHERE key = 'probe'", [])
            .expect("update");

        assert_eq!(
            db.get_meta("probe").expect("read"),
            Some("before".to_string())
        );

        writer.execute_batch("COMMIT").expect("commit");
        drop(writer);
        assert_eq!(
            db.get_meta("probe").expect("read"),
            Some("during".to_string())
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_single_card_lookup_and_negative_cache() {
        let fake_server = FakeScryfallServer::start(0)
            .await
            .expect("start fake server");
        let base_url = fake_server.base_url();

        let tmp = tempdir().expect("temp dir");
        let db_path = tmp.path().join("cards.sqlite");
        let db = CardDatabase::open(&db_path).expect("open db");
        let client = ScryfallClient::new(Some(&base_url));

        let found = client
            .lookup_named("Synthetic Secret Single")
            .expect("lookup");
        assert!(found.is_some());
        let card_val = found.unwrap();
        db.insert_card_json(&card_val).expect("insert card");

        let secret_ids = db
            .find_by_name("Synthetic Secret Single")
            .expect("find secret");
        assert_eq!(secret_ids.len(), 1);

        let not_found = client.lookup_named("Nonexistent Card").expect("lookup");
        assert!(not_found.is_none());
        db.record_miss("Nonexistent Card").expect("record miss");
        assert!(db.is_miss("Nonexistent Card").expect("is miss"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_milestone_2_deck_validation_and_storage() {
        let fake_server = FakeScryfallServer::start(0)
            .await
            .expect("start fake server");
        let base_url = fake_server.base_url();

        let tmp = tempdir().expect("temp dir");
        let db_path = tmp.path().join("cards.sqlite");
        let db = CardDatabase::open(&db_path).expect("open db");

        let client = ScryfallClient::new(Some(&base_url));
        let importer = BulkImporter::new(&client, &db, tmp.path());
        importer.update(|_| {}).expect("import");

        let deck_text = "Deck\n1 Synthetic Bear\n5 Synthetic Plains\n5 Synthetic Knight\n1 Synthetic Banned Artifact\n1 Made Up Card Name";
        let parsed = parse_decklist(deck_text);
        assert_eq!(parsed.entries.len(), 5);

        let report = validate_deck(&parsed, FormatKey::Modern, Some(&db));

        assert!(report.problems.iter().any(
            |p| p.message.contains("Synthetic Knight") && p.message.contains("The limit is 4")
        ));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.message.contains("banned in Modern"))
        );
        assert!(report.problems.iter().any(|p| {
            p.message
                .contains("\"Made Up Card Name\" is not in the card data")
        }));
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.target == "Deck" && p.message.contains("minimum is 60"))
        );

        assert_eq!(report.totals.unknown_count, 1);
        assert!(report.totals.illegal_count >= 2);
        assert_eq!(report.totals.deck_count, 13);

        let store = DeckStore::new(tmp.path());
        let created = store
            .create("My Deck", FormatKey::Modern, deck_text, Some(&db))
            .expect("create");
        assert_eq!(created.slug, "my-deck");

        let dropped_path = store.decks_dir().join("dropped-deck.txt");
        std::fs::write(&dropped_path, "4 Synthetic Bear").expect("write dropped");
        let list = store.list(Some(&db)).expect("list");
        assert!(
            list.iter()
                .any(|d| d.slug == "dropped-deck" && d.format == FormatKey::Freeform)
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn bulk_import_stores_attraction_lights_and_migrates_old_printings() {
        let tmp = tempdir().expect("temp dir");
        let db_path = tmp.path().join("cards.sqlite");
        {
            let legacy = rusqlite::Connection::open(&db_path).expect("open legacy");
            legacy
                .execute_batch(
                    "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                     INSERT INTO meta (key, value) VALUES ('schema_version', '4');
                     CREATE TABLE printings (
                         printing_id TEXT PRIMARY KEY,
                         oracle_id TEXT NOT NULL,
                         set_code TEXT NOT NULL,
                         collector_number TEXT NOT NULL,
                         lang TEXT NOT NULL,
                         released_at TEXT NOT NULL,
                         image_status TEXT NOT NULL,
                         image_uris TEXT NOT NULL
                     );",
                )
                .expect("create v4 table");
        }

        let fake_server = FakeScryfallServer::start(0)
            .await
            .expect("start fake server");
        let db = CardDatabase::open(&db_path).expect("migrate open");
        let client = ScryfallClient::new(Some(&fake_server.base_url()));
        let importer = BulkImporter::new(&client, &db, tmp.path());
        importer.update(|_| {}).expect("import");

        let default_pid = "ab1e0000-0000-0000-0000-000000000612";
        let alt_pid = "ab1e0000-0000-0000-0000-000000000615";
        assert_eq!(
            db.get_attraction_lights(default_pid).expect("default"),
            vec![2, 6]
        );
        assert_eq!(db.get_attraction_lights(alt_pid).expect("alt"), vec![1, 4]);
    }
}

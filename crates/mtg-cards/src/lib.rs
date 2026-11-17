//! Card database and decklists for Magic: The Gathering.

pub mod bulk;
pub mod db;
pub mod deck_store;
pub mod decklist;
pub mod format;
pub mod names;
pub mod scryfall;
pub mod support;
pub mod validate;

pub use bulk::{BulkImportSummary, BulkImporter};
pub use db::{CardDatabase, CardDetail, CardFace, CardRuling, SCHEMA_VERSION};
pub use deck_store::{DeckDetail, DeckMetadata, DeckStore, DeckSummary, ResolvedCardRef};
pub use decklist::{DeckSection, DecklistEntry, LineError, ParsedDecklist, parse_decklist};
pub use format::{FormatKey, card_copy_limit};
pub use names::{fold_name, is_ignored_layout};
pub use scryfall::{BulkDataItem, DownloadProgress, ScryfallClient};
pub use support::{SupportStatus, evaluate_support_status};
pub use validate::{
    ResolvedDeckEntry, ValidationProblem, ValidationReport, ValidationTotals, validate_deck,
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

        // First import should download 3 files
        let summary1 = importer.update(|_| {}).expect("first import");
        assert_eq!(summary1.files_downloaded, 3);
        assert!(summary1.cards > 0);
        assert!(summary1.printings > 0);

        // Check cards in DB
        let bear_ids = db.find_by_name("Synthetic Bear").expect("find bear");
        assert_eq!(bear_ids.len(), 1);
        let bear = db
            .get_card(&bear_ids[0])
            .expect("get bear")
            .expect("bear detail");
        assert_eq!(bear.name, "Synthetic Bear");
        assert_eq!(bear.faces.len(), 1);
        assert_eq!(bear.rulings.len(), 1);

        // Check split card
        let split_ids = db
            .find_by_name("Synthetic Fire // Synthetic Ice")
            .expect("find split");
        assert_eq!(split_ids.len(), 1);
        let split_by_face = db.find_by_name("Synthetic Ice").expect("find split face");
        assert_eq!(split_by_face, split_ids);

        // Check second import with same updated_at downloads 0 files
        let summary2 = importer.update(|_| {}).expect("second import");
        assert_eq!(summary2.files_downloaded, 0);

        // Check bumping updated_at triggers download
        fake_server.set_updated_at("2026-11-17T00:00:00Z");
        let summary3 = importer.update(|_| {}).expect("third import");
        assert_eq!(summary3.files_downloaded, 3);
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

        // Secret card only available through single-card route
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

        // Miss lookup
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

        // Decklist with multiple conditions:
        // 1. Synthetic Bear (legal creature)
        // 2. 5 copies of Synthetic Plains (Basic land, exempt from 4-copy limit)
        // 3. 5 copies of Synthetic Knight (exceeds 4-copy limit -> Illegal)
        // 4. Synthetic Banned Artifact (banned in Modern -> Illegal)
        // 5. Made Up Card Name (Unknown)
        // 6. Total deck count is < 60 (Deck too small)
        let deck_text = "Deck\n1 Synthetic Bear\n5 Synthetic Plains\n5 Synthetic Knight\n1 Synthetic Banned Artifact\n1 Made Up Card Name";
        let parsed = parse_decklist(deck_text);
        assert_eq!(parsed.entries.len(), 5);

        let report = validate_deck(&parsed, FormatKey::Modern, Some(&db));

        // Problems should include:
        // - 5 copies of Synthetic Knight (exceeds limit 4)
        // - Synthetic Banned Artifact is banned in Modern
        // - "Made Up Card Name" is not in the card data
        // - Deck cards < 60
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

        // Totals
        assert_eq!(report.totals.unknown_count, 1);
        assert!(report.totals.illegal_count >= 2);
        assert_eq!(report.totals.deck_count, 13);

        // Deck storage
        let store = DeckStore::new(tmp.path());
        let created = store
            .create("My Deck", FormatKey::Modern, deck_text, Some(&db))
            .expect("create");
        assert_eq!(created.slug, "my-deck");

        // Drop-in file by hand
        let dropped_path = store.decks_dir().join("dropped-deck.txt");
        std::fs::write(&dropped_path, "4 Synthetic Bear").expect("write dropped");
        let list = store.list(Some(&db)).expect("list");
        assert!(
            list.iter()
                .any(|d| d.slug == "dropped-deck" && d.format == FormatKey::Freeform)
        );
    }
}

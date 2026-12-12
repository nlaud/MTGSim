//! The catalog of a simulated or replayed game accepts the card names of the whole card
//! database, as the one of a live game does (rule 201.4).

use crate::common;

use common::{catalog_for, setup_test_environment, write_green_and_red_decks};

#[tokio::test(flavor = "multi_thread")]
async fn a_card_name_outside_the_decks_is_accepted() {
    let ctx = setup_test_environment().await;
    write_green_and_red_decks(&ctx);
    let catalog = catalog_for(&ctx, &["synthetic-green", "synthetic-red"]);

    // No deck of the game holds this card.
    assert!(
        catalog
            .peek("00000000-0000-0000-0000-000000000404")
            .is_none()
    );
    let found = catalog
        .validate_card_name("Synthetic Ghoul", None)
        .expect("a card name of the database");
    assert_eq!(found.canonical_name, "Synthetic Ghoul");
    assert!(
        catalog
            .validate_card_name("Synthetic Nonsense", None)
            .is_err()
    );
}

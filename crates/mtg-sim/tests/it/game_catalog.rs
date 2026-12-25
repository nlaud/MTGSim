use crate::common;

use common::{catalog_for, setup_test_environment, write_green_and_red_decks};

#[tokio::test(flavor = "multi_thread")]
async fn a_card_name_outside_the_decks_is_accepted() {
    let ctx = setup_test_environment().await;
    write_green_and_red_decks(&ctx);
    let catalog = catalog_for(&ctx, &["synthetic-green", "synthetic-red"]);

    assert!(
        catalog
            .peek("00000000-0000-0000-0000-000000000404")
            .is_none()
    );
    let found = catalog
        .validate_card_name("Synthetic Ghoul", None)
        .expect("a card name of the database");
    assert_eq!(found.canonical_name, "Synthetic Ghoul");
    for face in ["Synthetic Day", "Synthetic Night"] {
        let found = catalog
            .validate_card_name(face, None)
            .expect("each face of a double-faced card can be named");
        assert_eq!(found.canonical_name, face);
    }
    assert!(
        catalog
            .validate_card_name("Synthetic Day // Synthetic Night", None)
            .is_err()
    );
    assert!(
        catalog
            .validate_card_name("Synthetic Nonsense", None)
            .is_err()
    );
}

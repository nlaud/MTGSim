use mtg_text::parse_card;

/// A parsed mode lists the targets of its effects, and the card must ask for each target once
/// (rule 601.2c), not once for the mode and once more for its effect.
#[test]
fn a_chosen_mode_asks_for_its_target_once() {
    let card = parse_card(
        "Test Duet",
        Some("{0}"),
        "Sorcery",
        Some("Choose two -\n* Draw a card.\n* Test Duet deals 1 damage to any target."),
        None,
        None,
        None,
        None,
    )
    .expect("parse modal spell with a target");

    assert_eq!(card.targets_for_modes(&[0]).len(), 0);
    assert_eq!(card.targets_for_modes(&[1]).len(), 1);
    assert_eq!(card.targets_for_modes(&[0, 1]).len(), 1);
}

use mtg_text::parse_card;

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

#[test]
fn the_modes_of_an_x_spell_read_x_as_the_chosen_value() {
    let face = mtg_text::parse_single_face(
        "Test Choice",
        Some("{X}{G}"),
        "Sorcery",
        Some("Choose one -\n* You gain X life.\n* Target player mills X cards."),
        None,
        None,
        None,
        None,
    )
    .expect("the modes of an X spell parse");

    let [mtg_ir::Ability::Spell(effects)] = face.abilities.as_slice() else {
        panic!("expected one spell ability, got {:?}", face.abilities);
    };
    let [mtg_ir::effect::Effect::Modal(modes)] = effects.as_slice() else {
        panic!("expected a modal effect, got {effects:?}");
    };
    assert!(matches!(
        modes.modes[0].effects.as_slice(),
        [mtg_ir::effect::Effect::GainLife {
            amount: mtg_ir::obj_ref::Value::X,
            ..
        }]
    ));
}

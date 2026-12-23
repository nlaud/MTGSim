use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::{Ability, CardFace};

fn register_subtypes() {
    mtg_text::registry::register_type_line("Creature - Dragon Goblin Hydra");
}

fn try_parse(type_line: &str, text: &str) -> Option<CardFace> {
    register_subtypes();
    mtg_text::parse_single_face(
        "Test Card",
        Some("{1}"),
        type_line,
        Some(text),
        Some("1"),
        Some("1"),
        None,
        None,
    )
    .ok()
}

fn parse(type_line: &str, text: &str) -> CardFace {
    register_subtypes();
    mtg_text::parse_single_face(
        "Test Card",
        Some("{1}"),
        type_line,
        Some(text),
        Some("1"),
        Some("1"),
        None,
        None,
    )
    .unwrap_or_else(|e| panic!("{text:?} does not parse: {e:?}"))
}

fn behold_or_pay(face: &CardFace) -> Option<Option<String>> {
    face.additional_costs.iter().find_map(|cost| match cost {
        Cost::Behold { or_pay, .. } => Some(or_pay.as_ref().map(|m| format!("{m:?}"))),
        _ => None,
    })
}

#[test]
fn behold_or_pay_is_an_additional_cost_with_a_mana_alternative() {
    let face = parse(
        "Creature - Goblin",
        "As an additional cost to cast this spell, behold a Dragon or pay {2}.",
    );
    assert!(matches!(behold_or_pay(&face), Some(Some(_))));
}

#[test]
fn an_optional_behold_is_an_additional_cost_and_its_bonus_checks_that_it_was_paid() {
    let face = parse(
        "Instant",
        "As an additional cost to cast this spell, you may behold a Hydra.\nTarget player loses 1 life. If a Hydra was beheld, you gain 3 life.",
    );
    assert_eq!(behold_or_pay(&face), Some(None));
    assert!(
        format!("{:?}", face.abilities).contains("AdditionalCostPaid { action: Some(Behold) }")
    );
}

#[test]
fn behold_is_not_a_spell_effect() {
    assert!(try_parse("Sorcery", "Behold a Dragon. You gain 3 life.").is_none());
}

#[test]
fn an_entering_creature_fights_up_to_one_target_creature() {
    let face = parse(
        "Creature - Wolf",
        "When this creature enters, it fights up to one target nonartifact creature you don't control.",
    );
    let [Ability::Triggered(trigger)] = face.abilities.as_slice() else {
        panic!("expected one triggered ability, got {:?}", face.abilities);
    };
    let [
        Effect::Fight {
            second: Affected::Target(spec),
            ..
        },
    ] = trigger.effects.as_slice()
    else {
        panic!("expected a fight with a target, got {:?}", trigger.effects);
    };
    assert!(spec.up_to);
}

#[test]
fn a_creature_doubles_its_own_power_and_toughness() {
    let face = parse(
        "Creature - Human",
        "{3}{G}: Double this creature's power and toughness until end of turn.",
    );
    assert!(format!("{:?}", face.abilities).contains("ScalePt"));
}

#[test]
fn a_life_total_is_exchanged_with_the_toughness_of_this_creature() {
    let face = parse(
        "Creature - Plant",
        "Defender\n{0}: Exchange your life total with this creature's toughness.",
    );
    assert!(format!("{:?}", face.abilities).contains("ExchangeLifeWithToughness"));
}

#[test]
fn exchange_wordings_that_no_card_uses_do_not_parse() {
    for text in [
        "Exchange your life total with target creature's toughness.",
        "Exchange life totals with target player.",
        "Exchange your hand and exile.",
        "Exchange target player's hand and graveyard.",
    ] {
        assert!(try_parse("Sorcery", text).is_none(), "{text:?} parses");
    }
}

#[test]
fn a_mill_replacement_for_opponents_parses_and_one_for_you_does_not() {
    assert!(
        try_parse(
            "Enchantment",
            "If you would mill one or more cards, you mill twice that many cards instead.",
        )
        .is_none()
    );
    assert!(
        try_parse(
            "Enchantment",
            "If an opponent would mill one or more cards, they mill three times that many cards instead.",
        )
        .is_some()
    );
}

#[test]
fn printed_keyword_action_wordings_parse() {
    for text in [
        "You may collect evidence 4. If you do, you gain 1 life.",
        "You may forage. When you do, destroy target creature.",
        "You may waterbend {4}. If you do, draw a card.",
        "Each opponent blights 1.",
        "Time travel, then time travel.",
        "Incubate 2 twice.",
        "Manifest dread, then put a +1/+1 counter on that creature.",
        "Earthbend 1, then earthbend 1.",
        "All suspected creatures are no longer suspected.",
        "Each opponent faces a villainous choice - they lose 4 life, or that player sacrifices an untapped artifact of their choice.",
    ] {
        assert!(try_parse("Sorcery", text).is_some(), "{text:?}");
    }
    for text in [
        "{T}, Collect evidence 3: You gain 1 life.",
        "If an opponent would face a villainous choice, that player faces that choice an additional time.",
        "As long as Test Card is your Ring-bearer, it has trample.",
        "When Test Card enters, airbend up to one other target nonland permanent.",
    ] {
        assert!(try_parse("Creature - Goblin", text).is_some(), "{text:?}");
    }
}

#[test]
fn keyword_action_wordings_that_no_card_uses_do_not_parse() {
    for text in [
        "Collect evidence 4.",
        "Forage.",
        "Waterbend {3}.",
        "Draw a card twice.",
        "You sacrifice a creature of their choice.",
        "Target opponent faces a villainous choice - they lose 3 life.",
        "Target opponent faces a villainous choice - they lose 3 life, or you frobnicate a card.",
        "Target creature gets +2/+3 until end of turn. Up to one other target creature gets +2/+3 until end of turn.",
    ] {
        assert!(try_parse("Sorcery", text).is_none(), "{text:?}");
    }
    assert!(
        try_parse(
            "Creature - Goblin",
            "As long as an opponent controls no creatures, it has trample.",
        )
        .is_none()
    );
}

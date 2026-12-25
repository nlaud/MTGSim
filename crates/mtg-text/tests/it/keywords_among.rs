use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, KeywordPlace};
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::{Ability, CardFace};
use mtg_text::ParseError;

fn parse(text: &str) -> Result<CardFace, ParseError> {
    mtg_text::parse_single_face(
        "Test Card",
        Some("{1}"),
        "Creature - Spirit",
        Some(text),
        None,
        None,
        Some("2"),
        Some("2"),
    )
}

fn among(card_type: Option<CardType>, place: KeywordPlace) -> Vec<ContinuousModification> {
    vec![ContinuousModification::KeywordsAmong {
        kinds: vec![
            KeywordId::Flying,
            KeywordId::Hexproof,
            KeywordId::Landwalk,
            KeywordId::Protection,
        ],
        card_type,
        place,
    }]
}

const LIST: &str = "The same is true for hexproof, landwalk, and protection.";

#[test]
fn a_static_ability_reads_the_cards_of_a_place() {
    for (text, expected) in [
        (
            "Test Card has flying as long as a card exiled with it has flying.",
            among(None, KeywordPlace::ExiledWithSource),
        ),
        (
            "As long as a creature card with flying is in a graveyard, Test Card has flying.",
            among(Some(CardType::Creature), KeywordPlace::AnyGraveyard),
        ),
        (
            "This creature has flying as long as a card in your graveyard has flying.",
            among(None, KeywordPlace::YourGraveyard),
        ),
    ] {
        let face = parse(&format!("{text} {LIST}")).unwrap();
        let [Ability::Static(ability)] = face.abilities.as_slice() else {
            panic!("expected a static ability, got {:?}", face.abilities);
        };
        assert_eq!(ability.modifications, expected, "{text}");
        assert_eq!(ability.condition, None);
    }
}

#[test]
fn an_effect_reads_the_creatures_you_control() {
    let face = parse(&format!(
        "At the beginning of combat on your turn, creatures you control gain flying until end of turn if a creature you control has flying. {LIST}"
    ))
    .unwrap();
    let [Ability::Triggered(ability)] = face.abilities.as_slice() else {
        panic!("expected a triggered ability, got {:?}", face.abilities);
    };
    let [Effect::Continuous { modifications, .. }] = ability.effects.as_slice() else {
        panic!("expected one effect, got {:?}", ability.effects);
    };
    assert_eq!(
        *modifications,
        among(Some(CardType::Creature), KeywordPlace::YouControl)
    );
}

#[test]
fn a_list_with_a_word_that_is_no_keyword_stays_unsupported() {
    assert!(
        parse("This creature has flying as long as a card in your graveyard has flying. The same is true for hexproof and testing.")
            .is_err()
    );
}

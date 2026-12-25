use mtg_ir::continuous::ContinuousModification;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::{ObjRef, PlayerRef};
use mtg_ir::replacement::ReplacementKind;
use mtg_ir::target::TargetFilter;
use mtg_ir::trigger::PlayerFilter;
use mtg_ir::{Ability, CardFace};

fn parse(type_line: &str, text: &str) -> CardFace {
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

fn activated_costs(face: &CardFace) -> &[Cost] {
    match face.abilities.as_slice() {
        [Ability::Activated { costs, .. }] => costs,
        other => panic!("expected one activated ability, got {other:?}"),
    }
}

#[test]
fn discarding_the_card_is_a_cost_that_names_the_hand() {
    let face = parse("Creature - Scout", "{1}, Discard this card: Draw a card.");
    assert!(activated_costs(&face).contains(&Cost::DiscardSelf));
}

#[test]
fn revealing_the_card_from_the_hand_is_a_cost() {
    let face = parse(
        "Creature - Spirit",
        "{1}, Reveal this card from your hand: You gain 2 life.",
    );
    assert!(activated_costs(&face).contains(&Cost::RevealSelfFromHand));
}

#[test]
fn a_dying_creature_shuffles_itself_into_its_owners_library() {
    let face = parse(
        "Creature - Beast",
        "When this creature is put into a graveyard from the battlefield, shuffle it into its owner's library.",
    );
    let [Ability::Triggered(trigger)] = face.abilities.as_slice() else {
        panic!("expected one triggered ability, got {:?}", face.abilities);
    };
    assert_eq!(
        trigger.effects.as_slice(),
        [Effect::ShuffleIntoLibrary {
            objects: Affected::Ref(ObjRef::Source),
            library: PlayerRef::Owner(ObjRef::Source),
        }]
    );
}

#[test]
fn up_to_n_target_cards_from_your_graveyard_shuffle_into_your_library() {
    let face = parse(
        "Sorcery",
        "Shuffle up to three target cards from your graveyard into your library.",
    );
    let [Ability::Spell(effects)] = face.abilities.as_slice() else {
        panic!("expected a spell ability, got {:?}", face.abilities);
    };
    let [
        Effect::ShuffleIntoLibrary {
            objects: Affected::Target(spec),
            library: PlayerRef::You,
        },
    ] = effects.as_slice()
    else {
        panic!("expected a targeted shuffle, got {effects:?}");
    };
    assert!(matches!(spec.filter, TargetFilter::CardInYourGraveyard(_)));
    assert_eq!(spec.count, 3);
    assert!(spec.up_to);
}

#[test]
fn looking_at_more_cards_while_surveilling_is_a_static_ability() {
    for (text, extra) in [
        (
            "You may look at an additional card each time you surveil.",
            1,
        ),
        (
            "You may look at an additional three cards each time you surveil.",
            3,
        ),
    ] {
        let face = parse("Enchantment", text);
        let [Ability::Static(sa)] = face.abilities.as_slice() else {
            panic!(
                "expected one static ability for {text:?}, got {:?}",
                face.abilities
            );
        };
        assert_eq!(
            sa.modifications,
            [ContinuousModification::SurveilBonus(extra)]
        );
    }
}

#[test]
fn an_opponent_searching_only_the_top_cards_is_a_replacement() {
    let face = parse(
        "Creature - Bird",
        "If an opponent would search a library, that player searches the top five cards of that library instead.",
    );
    let [Ability::Static(sa)] = face.abilities.as_slice() else {
        panic!("expected one static ability, got {:?}", face.abilities);
    };
    let kind = &sa.replacement.as_ref().expect("a replacement").kind;
    assert_eq!(
        kind,
        &ReplacementKind::SearchLibraryTop {
            player: PlayerFilter::Opponent,
            count: 5,
        }
    );
}

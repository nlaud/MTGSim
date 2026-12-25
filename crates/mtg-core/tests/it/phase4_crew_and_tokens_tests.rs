use mtg_core::decision::{Decision, DecisionRequest};
use mtg_core::game::Game;
use mtg_core::object::{ObjectKind, ObjectState, PlayerId};
use mtg_core::qty::Qty;
use mtg_core::{CardDef, FormatConfig, Phase, SimpleCatalog, Step};
use mtg_ir::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::{PlayerRef, Value};
use std::sync::Arc;

fn make_game(cards: Vec<CardDef>) -> Game {
    let mut catalog = SimpleCatalog::new();
    for c in cards {
        catalog.add(c);
    }
    let config = FormatConfig {
        player_count: 2,
        starting_life: Qty::from(20),
        starting_hand_size: 0,
        ..FormatConfig::default()
    };
    let mut game = Game::new(
        config,
        mtg_core::SeatDeck::from_mains(vec![vec![], vec![]]),
        42,
        Arc::new(catalog),
    )
    .expect("game new");
    game.stage = mtg_core::GameStage::Play;
    game.turn_number = 1;
    game.phase = Phase::PreCombatMain;
    game.step = Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);
    game
}

fn creature(id: &str, power: i32) -> CardDef {
    CardDef::from_face(
        id,
        CardFace {
            name: id.to_string(),
            card_types: vec![CardType::Creature],
            power: Some(power),
            toughness: Some(power),
            ..CardFace::default()
        },
    )
}

fn crew_ability(power: u32) -> Ability {
    Ability::Activated {
        costs: vec![Cost::Crew(power)],
        effects: vec![Effect::Continuous {
            affected: mtg_ir::effect::Affected::Filtered(mtg_ir::Filter::SelfRef),
            modifications: vec![mtg_ir::continuous::ContinuousModification::AddType(
                CardType::Creature,
            )],
            duration: mtg_ir::continuous::EffectDuration::UntilEndOfTurn,
        }],
        is_mana_ability: false,
        restrictions: Vec::new(),
        keyword: None,
    }
}

#[test]
fn crew_asks_which_creatures_to_tap() {
    let rig = CardDef::from_face(
        "test-rig",
        CardFace {
            name: "Test Rig".to_string(),
            card_types: vec![CardType::Artifact],
            subtypes: vec!["Vehicle".to_string()],
            power: Some(3),
            toughness: Some(3),
            abilities: vec![crew_ability(1)],
            ..CardFace::default()
        },
    );
    let mut game = make_game(vec![rig, creature("test-a", 1), creature("test-b", 2)]);
    let rig_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-rig", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        rig_id,
    );
    let a_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-a", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        a_id,
    );
    let b_id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-b", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        b_id,
    );
    game.advance();
    let decisions = game.decision_log.len();
    game.submit(Decision::ActivateAbility {
        group_id: rig_id,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .expect("activate crew");

    let Some(DecisionRequest::ChooseCrew { power, options, .. }) = game.pending_request.clone()
    else {
        panic!("expected ChooseCrew, got {:?}", game.pending_request);
    };
    assert_eq!(power, 1);
    assert_eq!(options.len(), 2);

    game.submit(Decision::CancelCast).expect("cancel");
    assert_eq!(game.decision_log.len(), decisions);
    assert!(matches!(
        game.pending_request,
        Some(DecisionRequest::Priority { .. })
    ));
    game.submit(Decision::ActivateAbility {
        group_id: rig_id,
        ability_index: 0,
        qty: Qty::ONE,
        color_choices: None,
    })
    .expect("activate crew again");

    assert!(
        game.submit(Decision::ChooseCrew {
            choices: Vec::new()
        })
        .is_err()
    );

    game.submit(Decision::ChooseCrew {
        choices: vec![(b_id, Qty::ONE)],
    })
    .expect("choose crew");
    assert!(game.battlefield.find(b_id).is_some_and(|g| g.state.tapped));
    assert!(game.battlefield.find(a_id).is_some_and(|g| !g.state.tapped));
    assert_eq!(game.stack.len(), 1);
    assert!(
        game.full_log()
            .iter()
            .any(|line| line == "Seat 1 activates Test Rig")
    );
}

#[test]
fn a_token_has_the_abilities_it_is_created_with() {
    let spell = CardDef::from_face(
        "test-maker",
        CardFace {
            name: "Test Maker".to_string(),
            card_types: vec![CardType::Sorcery],
            mana_cost: Some(ManaCost::default()),
            abilities: vec![Ability::Spell(vec![Effect::CreateToken {
                count: Value::Fixed(Qty::ONE),
                power: 0,
                toughness: 0,
                colors: Vec::new(),
                subtypes: vec!["Vehicle".to_string()],
                card_types: vec![CardType::Artifact],
                keywords: Vec::new(),
                abilities: vec![
                    crew_ability(2),
                    Ability::Static(mtg_ir::StaticAbility {
                        filter: mtg_ir::Filter::SelfRef,
                        modifications: vec![
                            mtg_ir::continuous::ContinuousModification::AddKeyword(
                                mtg_ir::KeywordId::Haste,
                            ),
                        ],
                        condition: None,
                        replacement: None,
                    }),
                ],
                player: PlayerRef::You,
                name: None,
                supertypes: Vec::new(),
            }])],
            ..CardFace::default()
        },
    );
    let mut game = make_game(vec![spell]);
    let spell_id = game.gen_group_id();
    game.players[0].hand.insert(
        ObjectState::new_card("test-maker", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        spell_id,
    );
    game.advance();
    game.submit(Decision::CastSpell { group_id: spell_id })
        .expect("cast");
    for _ in 0..2 {
        game.advance();
        game.submit(Decision::PassPriority).expect("pass");
    }
    let token = game
        .battlefield
        .groups
        .iter()
        .find(|g| matches!(g.state.kind, ObjectKind::Token(_)))
        .expect("a token");
    let ObjectKind::Token(def) = &token.state.kind else {
        unreachable!();
    };
    assert_eq!(def.name, "Vehicle");
    assert_eq!(def.abilities.len(), 2);
    assert!(
        game.compute_characteristics(token)
            .keywords
            .contains(&mtg_ir::KeywordId::Haste)
    );
    assert!(
        game.compute_characteristics(token).iter_abilities().any(
            |a| matches!(a, Ability::Activated { costs, .. } if costs == &vec![Cost::Crew(2)])
        )
    );
}

#[test]
fn a_sandbox_token_brings_a_keyword_that_no_card_of_the_game_has() {
    let mut game = make_game(Vec::new());
    game.advance();
    game.submit(Decision::CreateTokens {
        seat: 0,
        definition: serde_json::from_value(serde_json::json!({
            "name": "Test Racer",
            "cardTypes": ["artifact"],
            "supertypes": [],
            "subtypes": [],
            "colors": [],
            "power": null,
            "toughness": null,
            "keywords": [],
            "abilities": [{ "keyword": "startYourEngines" }]
        }))
        .unwrap(),
        qty: Qty::ONE,
    })
    .unwrap();
    game.advance();
    assert_eq!(game.players[0].speed, Some(1));
}

fn sandbox_creature(
    game: &mut Game,
    keywords: serde_json::Value,
) -> Result<(), mtg_core::DecisionError> {
    game.submit(Decision::CreateTokens {
        seat: 0,
        definition: serde_json::from_value(serde_json::json!({
            "name": "Test Herald",
            "cardTypes": ["creature"],
            "supertypes": [],
            "subtypes": [],
            "colors": [],
            "power": 2,
            "toughness": 2,
            "keywords": keywords
        }))
        .unwrap(),
        qty: Qty::ONE,
    })
}

#[test]
fn a_keyword_named_alone_works_on_a_sandbox_token() {
    let mut game = make_game(Vec::new());
    game.advance();
    sandbox_creature(&mut game, serde_json::json!(["flying", "exalted"])).unwrap();
    let token = game.battlefield.groups.last().unwrap();
    let computed = game.compute_characteristics(token);
    assert!(computed.keywords.contains(&mtg_ir::KeywordId::Flying));
    assert_eq!(
        mtg_core::keywords::keyword_abilities(&computed.abilities, mtg_ir::KeywordId::Exalted)
            .count(),
        1
    );
}

#[test]
fn a_sandbox_token_is_refused_a_keyword_without_its_number() {
    let mut game = make_game(Vec::new());
    game.advance();
    assert!(sandbox_creature(&mut game, serde_json::json!(["afflict"])).is_err());
    assert!(game.battlefield.groups.is_empty());
}

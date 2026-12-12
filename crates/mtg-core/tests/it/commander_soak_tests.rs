//! A four-seat Commander soak test: random legal decisions with partners, companions and
//! players leaving, checking the invariants after every decision. Every card here is invented.

use mtg_core::{
    CardDef, CommanderRules, Decision, DecisionRequest, FormatConfig, Game, GameStage, Qty, Rng,
    SeatDeck, SimpleCatalog, check_game_invariants, generate_legal_decision,
};
use mtg_ir::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::PlayerRef;
use std::sync::Arc;

fn catalog() -> Arc<SimpleCatalog> {
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::from_face(
        "test-forest",
        CardFace {
            name: "Test Forest".to_string(),
            card_types: vec![CardType::Land],
            abilities: vec![Ability::Activated {
                costs: vec![Cost::Tap],
                effects: vec![Effect::AddMana {
                    player: PlayerRef::You,
                    mana: ManaProduction::Fixed(ManaCost {
                        green: 1,
                        ..ManaCost::default()
                    }),
                }],
                is_mana_ability: true,
                restrictions: vec![],
            }],
            ..Default::default()
        },
    ));
    for (id, name, generic) in [
        ("test-captain", "Test Captain", 1),
        ("test-warden", "Test Warden", 1),
        ("test-scout", "Test Scout", 0),
    ] {
        catalog.add(CardDef::from_face(
            id,
            CardFace {
                name: name.to_string(),
                card_types: vec![CardType::Creature],
                power: Some(2),
                toughness: Some(2),
                mana_cost: Some(ManaCost {
                    generic,
                    green: 1,
                    ..ManaCost::default()
                }),
                ..Default::default()
            },
        ));
    }
    Arc::new(catalog)
}

fn deck(commanders: &[&str], companion: Option<&str>) -> SeatDeck {
    let mut main = vec!["test-forest".to_string(); 24];
    main.extend(vec!["test-scout".to_string(); 16]);
    SeatDeck {
        main,
        commanders: commanders.iter().map(|c| c.to_string()).collect(),
        commander_colors: Vec::new(),
        companion: companion.map(str::to_string),
        sideboard: Vec::new(),
        stickers: Vec::new(),
        circled: Vec::new(),
    }
}

fn play(seed: u64) -> (Game, u32, usize) {
    let config = FormatConfig {
        player_count: 4,
        starting_life: Qty::from(40),
        commander: Some(CommanderRules::default()),
        ..FormatConfig::default()
    };
    let decks = vec![
        deck(&["test-captain", "test-warden"], None),
        deck(&["test-captain"], Some("test-warden")),
        deck(&["test-warden"], None),
        deck(&[], Some("test-captain")),
    ];
    let mut game = Game::new(config, decks, seed, catalog()).expect("game");
    let mut rng = Rng::seed_from_u64(seed ^ 0x5eed);
    let mut commander_casts = 0;
    let mut companions_taken = 0;
    for step in 0..1200 {
        if matches!(game.stage, GameStage::Over(_)) {
            break;
        }
        let request = game.advance();
        if matches!(request, DecisionRequest::GameOver(_)) {
            break;
        }
        // Seats leave the game now and then.
        if step == 500 && !game.players[2].lost {
            game.submit(Decision::Concede { seat: 2 }).expect("concede");
            check_game_invariants(&game).unwrap();
            continue;
        }
        let decision = generate_legal_decision(&game, &mut rng).unwrap_or(Decision::PassPriority);
        let casts_before: u32 = game.commander_casts.iter().sum();
        let used_before = game.companion_used.iter().filter(|u| **u).count();
        game.submit(decision)
            .unwrap_or_else(|e| panic!("legal decision failed at step {step}: {e:?}"));
        commander_casts += game.commander_casts.iter().sum::<u32>() - casts_before;
        companions_taken += game.companion_used.iter().filter(|u| **u).count() - used_before;
        if let Err(e) = check_game_invariants(&game) {
            panic!("seed {seed} step {step}: {e}");
        }
    }
    (game, commander_casts, companions_taken)
}

#[test]
fn four_seat_commander_soak_keeps_the_invariants() {
    let mut casts = 0;
    let mut companions = 0;
    for seed in 0..4 {
        let (_, c, k) = play(seed);
        casts += c;
        companions += k;
    }
    assert!(casts > 0, "the soak cast a commander from the command zone");
    assert!(companions > 0, "the soak took a companion");
}

use mtg_core::decision::{Decision, DecisionRequest};
use mtg_core::game::Game;
use mtg_core::rng::Rng;
use mtg_core::{CardDef, CardType, FormatConfig, SimpleCatalog};
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;
use mtg_ir::{Ability, CardFace};
use mtg_sim::bot::{candidate_decisions, is_legal};
use std::sync::Arc;

fn creature(name: &str, size: i32, abilities: Vec<Ability>) -> CardDef {
    CardDef::from_face(
        name,
        CardFace {
            name: name.to_string(),
            card_types: vec![CardType::Creature],
            mana_cost: Some(ManaCost::default()),
            power: Some(size),
            toughness: Some(size),
            abilities,
            ..Default::default()
        },
    )
}

#[test]
fn bots_attack_in_bands_and_answer_every_division() {
    let mut catalog = SimpleCatalog::new();
    catalog.add(creature(
        "test-bander",
        1,
        vec![Ability::Keyword(KeywordId::Banding)],
    ));
    catalog.add(creature("test-bear", 2, Vec::new()));
    let catalog = Arc::new(catalog);
    let mut deck = vec!["test-bander".to_string(); 20];
    deck.extend(vec!["test-bear".to_string(); 20]);
    let mut bands_seen = 0;
    let mut divided_by_opponent = 0;
    for seed in 0..12 {
        let mut game = Game::new(
            FormatConfig {
                player_count: 2,
                ..FormatConfig::default()
            },
            mtg_core::SeatDeck::from_mains(vec![deck.clone(); 2]),
            seed + 1,
            catalog.clone(),
        )
        .expect("game");
        let mut rng = Rng::seed_from_u64(seed);
        for _ in 0..1500 {
            let request = game.advance();
            if matches!(request, DecisionRequest::GameOver(_)) {
                break;
            }
            if let DecisionRequest::AssignCombatDamage { seat, choices, .. } = &request {
                divided_by_opponent += choices
                    .iter()
                    .filter(|c| c.blocking == (*seat == game.active_player))
                    .count();
            }
            let candidates = candidate_decisions(&game);
            for candidate in &candidates {
                assert!(
                    is_legal(&game, candidate),
                    "illegal candidate {candidate:?} for {request:?}"
                );
            }
            let band = candidates.iter().find(
                |c| matches!(c, Decision::DeclareAttackers { bands, .. } if !bands.is_empty()),
            );
            bands_seen += usize::from(band.is_some());
            let pick = rng.next_bounded(candidates.len() as u64) as usize;
            let decision = band.unwrap_or(&candidates[pick]).clone();
            game.submit(decision).expect("submit");
        }
    }
    assert!(bands_seen > 0, "no bands");
    assert!(divided_by_opponent > 0, "no division by the other player");
}

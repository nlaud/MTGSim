use mtg_core::pile_check::{PileCheck, check_decision};
use mtg_core::{
    CardDef, Decision, DecisionRequest, FormatConfig, Game, GameStage, GroupId, ObjectState, Phase,
    PlayerId, PriorityAction, Qty, SimpleCatalog, Step, TargetChoice,
};
use mtg_ir::mana::ManaColor;
use std::sync::Arc;

fn card(
    catalog: &mut SimpleCatalog,
    id: &str,
    name: &str,
    cost: Option<&str>,
    types: &str,
    text: Option<&str>,
    pt: Option<&str>,
) {
    mtg_text::registry::register_type_line(types);
    let (power, toughness) = match pt {
        Some(pt) => {
            let (p, t) = pt.split_once('/').expect("power/toughness");
            (Some(p), Some(t))
        }
        None => (None, None),
    };
    let face = mtg_text::parse_card(name, cost, types, text, power, toughness, None, None)
        .unwrap_or_else(|e| panic!("parse {name}: {e:?}"));
    catalog.add(CardDef::from_face(id, face));
}

fn table(catalog: SimpleCatalog) -> Game {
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
    game.stage = GameStage::Play;
    game.turn_number = 1;
    game.phase = Phase::PreCombatMain;
    game.step = Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);
    game
}

fn put(game: &mut Game, id: &str, seat: usize, count: usize, hand: bool) -> GroupId {
    let mut last = GroupId(0);
    for _ in 0..count {
        let gid = game.gen_group_id();
        let state = ObjectState::new_card(id, PlayerId(seat));
        last = if hand {
            game.players[seat]
                .hand
                .insert(state, Qty::ONE, mtg_core::PilePin::Unpinned, gid)
        } else {
            game.battlefield
                .insert(state, Qty::ONE, mtg_core::PilePin::Unpinned, gid)
        };
    }
    last
}

fn find_in_hand(game: &Game, seat: usize, id: &str) -> GroupId {
    game.players[seat]
        .hand
        .groups
        .iter()
        .find(|g| g.state.kind == mtg_core::ObjectKind::Card(id.to_string()))
        .expect("card in hand")
        .id
}

fn checked(game: &mut Game, decision: Decision) -> PileCheck {
    let result = check_decision(game, &decision);
    game.submit(decision).expect("decision accepted");
    game.advance();
    result
}

#[test]
fn a_land_that_joins_a_pile_triggers_like_any_other() {
    let mut catalog = SimpleCatalog::new();
    card(
        &mut catalog,
        "test-forest",
        "Test Forest",
        None,
        "Land - Forest",
        Some("{T}: Add {G}."),
        None,
    );
    card(
        &mut catalog,
        "test-scout",
        "Test Scout",
        Some("{1}{G}"),
        "Creature - Insect Scout",
        Some("Whenever a land you control enters, you gain 1 life."),
        Some("2/2"),
    );
    let mut game = table(catalog);
    put(&mut game, "test-scout", 0, 1, false);
    put(&mut game, "test-forest", 0, 1, false);
    put(&mut game, "test-forest", 0, 1, true);
    game.advance();
    let land = find_in_hand(&game, 0, "test-forest");
    let result = checked(&mut game, Decision::PlayLand { group_id: land });
    assert_eq!(result, PileCheck::Matched, "{result:?}");
}

#[test]
fn countering_one_of_two_equal_spells_leaves_the_other() {
    let mut catalog = SimpleCatalog::new();
    card(
        &mut catalog,
        "test-mountain",
        "Test Mountain",
        None,
        "Land - Mountain",
        Some("{T}: Add {R}."),
        None,
    );
    card(
        &mut catalog,
        "test-island",
        "Test Island",
        None,
        "Land - Island",
        Some("{T}: Add {U}."),
        None,
    );
    card(
        &mut catalog,
        "test-zap",
        "Test Zap",
        Some("{R}"),
        "Instant",
        Some("Test Zap deals 2 damage to any target."),
        None,
    );
    card(
        &mut catalog,
        "test-deny",
        "Test Deny",
        Some("{U}"),
        "Instant",
        Some("Counter target spell."),
        None,
    );
    let mut game = table(catalog);
    put(&mut game, "test-zap", 0, 2, true);
    put(&mut game, "test-mountain", 0, 2, false);
    put(&mut game, "test-deny", 1, 1, true);
    put(&mut game, "test-island", 1, 1, false);
    game.advance();
    let mut results = Vec::new();
    for _ in 0..2 {
        let zap = find_in_hand(&game, 0, "test-zap");
        results.push(checked(&mut game, Decision::CastSpell { group_id: zap }));
        results.push(checked(
            &mut game,
            Decision::ChooseTargets {
                targets: vec![TargetChoice::Player(PlayerId(1))],
            },
        ));
        results.push(checked(&mut game, Decision::PayMana { auto: true }));
    }
    results.push(checked(&mut game, Decision::PassPriority));
    let deny = find_in_hand(&game, 1, "test-deny");
    let zap = game
        .stack
        .iter_top_to_bottom()
        .next()
        .expect("a Zap on the stack")
        .id;
    results.push(checked(&mut game, Decision::CastSpell { group_id: deny }));
    results.push(checked(
        &mut game,
        Decision::ChooseTargets {
            targets: vec![TargetChoice::Object(zap)],
        },
    ));
    results.push(checked(&mut game, Decision::PayMana { auto: true }));
    for _ in 0..4 {
        results.push(checked(&mut game, Decision::PassPriority));
    }
    let bad: Vec<_> = results
        .iter()
        .filter(|r| matches!(r, PileCheck::Mismatch(_)))
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
    let _ = (
        ManaColor::Red,
        DecisionRequest::Mulligan {
            seat: 0,
            mulligan_count: 0,
            exile_and_draw_cards: None,
        },
        PriorityAction::PlayLand {
            group_id: GroupId(0),
        },
    );
}

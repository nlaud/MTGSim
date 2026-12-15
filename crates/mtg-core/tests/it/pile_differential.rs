use mtg_core::pile_check::{PileCheck, check_decision};
use mtg_core::{
    CardDef, Decision, DecisionRequest, FormatConfig, Game, GameStage, GroupId, ObjectKind,
    ObjectState, Phase, PlayerId, Qty, SimpleCatalog, Step, TargetChoice,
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
    pt: Option<(&str, &str)>,
) {
    mtg_text::registry::register_type_line(types);
    let (power, toughness) = pt.map_or((None, None), |(p, t)| (Some(p), Some(t)));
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

fn put(game: &mut Game, id: &str, seat: usize, count: usize, in_hand: bool) {
    for _ in 0..count {
        let gid = game.gen_group_id();
        let state = ObjectState::new_card(id, PlayerId(seat));
        if in_hand {
            game.players[seat]
                .hand
                .insert(state, Qty::ONE, mtg_core::PilePin::Unpinned, gid);
        } else {
            game.battlefield
                .insert(state, Qty::ONE, mtg_core::PilePin::Unpinned, gid);
        }
    }
}

fn find_in_hand(game: &Game, seat: usize, id: &str) -> GroupId {
    game.players[seat]
        .hand
        .groups
        .iter()
        .find(|g| g.state.kind == ObjectKind::Card(id.to_string()))
        .expect("card in hand")
        .id
}

fn checked(game: &mut Game, decision: Decision) -> PileCheck {
    let result = check_decision(game, &decision);
    game.submit(decision).expect("decision accepted");
    game.advance();
    result
}

fn mismatches(results: &[PileCheck]) -> Vec<&PileCheck> {
    results
        .iter()
        .filter(|r| matches!(r, PileCheck::Mismatch(_)))
        .collect()
}

fn land_and_scout_catalog() -> SimpleCatalog {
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
        Some(("2", "2")),
    );
    catalog
}

fn counter_catalog() -> SimpleCatalog {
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
    catalog
}

fn play_land_beside(lands_in_play: usize) -> PileCheck {
    let mut game = table(land_and_scout_catalog());
    put(&mut game, "test-scout", 0, 1, false);
    put(&mut game, "test-forest", 0, lands_in_play, false);
    put(&mut game, "test-forest", 0, 1, true);
    game.advance();
    let land = find_in_hand(&game, 0, "test-forest");
    checked(&mut game, Decision::PlayLand { group_id: land })
}

fn cast_zaps_then_counter_one(zaps: usize) -> Vec<PileCheck> {
    let mut game = table(counter_catalog());
    put(&mut game, "test-zap", 0, zaps, true);
    put(&mut game, "test-mountain", 0, zaps, false);
    put(&mut game, "test-deny", 1, 1, true);
    put(&mut game, "test-island", 1, 1, false);
    game.advance();
    let mut results = Vec::new();
    for _ in 0..zaps {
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
    results
}

#[test]
fn zones_that_keep_objects_apart_do_not_merge_equal_ones() {
    let mut merged = table(land_and_scout_catalog());
    put(&mut merged, "test-forest", 0, 3, false);
    assert_eq!(merged.battlefield.groups.len(), 1);

    let mut apart = table(land_and_scout_catalog());
    apart.keep_piles_apart();
    put(&mut apart, "test-forest", 0, 3, false);
    assert_eq!(apart.battlefield.groups.len(), 3);
}

#[test]
fn a_land_played_beside_no_equal_land_matches_the_split_game() {
    let result = play_land_beside(0);
    assert_eq!(result, PileCheck::Matched, "{result:?}");
}

#[test]
fn a_land_that_joins_a_pile_triggers_like_any_other() {
    let result = play_land_beside(1);
    assert_eq!(result, PileCheck::Matched, "{result:?}");
}

#[test]
fn countering_the_only_spell_matches_the_split_game() {
    let results = cast_zaps_then_counter_one(1);
    assert!(mismatches(&results).is_empty(), "{results:#?}");
    assert!(results.contains(&PileCheck::Matched));
}

#[test]
fn countering_one_of_two_equal_spells_leaves_the_other() {
    let results = cast_zaps_then_counter_one(2);
    assert!(mismatches(&results).is_empty(), "{results:#?}");
    assert!(results.contains(&PileCheck::Matched));
}

#[test]
fn a_land_tapped_for_circled_mana_into_a_pile_still_asks_for_its_color() {
    let mut catalog = SimpleCatalog::new();
    card(
        &mut catalog,
        "test-spire",
        "Test Spire",
        None,
        "Land",
        Some("{T}: Add one mana of either circled color."),
        None,
    );
    let mut game = table(catalog);
    put(&mut game, "test-spire", 0, 1, false);
    game.battlefield.groups[0].state.tapped = true;
    put(&mut game, "test-spire", 0, 1, false);
    game.players[0].circled.push((
        "test-spire".to_string(),
        vec![ManaColor::White, ManaColor::Green],
    ));
    game.advance();
    let untapped = game.battlefield.groups[1].id;
    let result = checked(
        &mut game,
        Decision::ActivateAbility {
            group_id: untapped,
            ability_index: 0,
            qty: Qty::ONE,
            color_choices: None,
        },
    );
    assert_eq!(result, PileCheck::Matched, "{result:?}");
    assert!(matches!(
        game.pending_request,
        Some(DecisionRequest::ChooseColorChoice { .. })
    ));
}

fn stock_libraries(game: &mut Game) {
    for seat in 0..2 {
        for _ in 0..10 {
            let gid = game.gen_group_id();
            let state = ObjectState::new_card("test-totem", PlayerId(seat));
            game.players[seat]
                .library
                .push_bottom(mtg_core::Group::new(gid, Qty::ONE, state));
        }
    }
}

fn answer_by_passing(game: &Game) -> Decision {
    match &game.pending_request {
        Some(DecisionRequest::DeclareAttackers { .. }) => {
            Decision::DeclareAttackers { attacks: vec![] }
        }
        Some(DecisionRequest::DeclareBlockers { .. }) => {
            Decision::DeclareBlockers { blocks: vec![] }
        }
        _ => Decision::PassPriority,
    }
}

#[test]
fn a_token_keeps_naming_its_creator_when_the_creator_joins_a_pile() {
    let mut catalog = SimpleCatalog::new();
    card(
        &mut catalog,
        "test-totem",
        "Test Totem",
        Some("{0}"),
        "Artifact",
        Some("{T}: Create a 1/1 green Insect creature token."),
        None,
    );
    let mut game = table(catalog);
    put(&mut game, "test-totem", 0, 2, false);
    stock_libraries(&mut game);
    game.advance();
    let totem = game.battlefield.groups[0].id;
    let mut results = vec![checked(
        &mut game,
        Decision::ActivateAbility {
            group_id: totem,
            ability_index: 0,
            qty: Qty::ONE,
            color_choices: None,
        },
    )];
    while (game.turn_number < 3 || game.step != Step::PreCombatMain)
        && game.stage == GameStage::Play
    {
        let decision = answer_by_passing(&game);
        results.push(checked(&mut game, decision));
    }
    assert!(
        mismatches(&results).is_empty(),
        "{:#?}",
        mismatches(&results)
    );
    let token = game
        .battlefield
        .groups
        .iter()
        .find(|g| matches!(g.state.kind, ObjectKind::Token(_)))
        .expect("the token is still there");
    let creator = token.state.put_with.expect("the token names its creator");
    assert!(game.battlefield.find(creator).is_some());
}

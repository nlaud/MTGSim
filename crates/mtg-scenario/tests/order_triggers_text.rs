use mtg_core::{
    CardDef, DecisionRequest, FormatConfig, Game, ObjectState, PlayerId, Qty, SimpleCatalog,
};
use std::sync::Arc;

/// Two triggers of one source on the same event are offered with their own rules text (603.3b).
#[test]
fn order_triggers_request_names_each_ability_by_its_text() {
    let face = mtg_text::parse_card(
        "Test Twin",
        Some("{2}{B}"),
        "Creature - Vampire",
        Some(
            "Whenever a creature you control dies, you gain 2 life.\nWhenever a creature you control dies, you draw a card and lose 1 life.",
        ),
        Some("2"),
        Some("2"),
        None,
        None,
    )
    .expect("parse");
    let dies = mtg_text::parse_card(
        "Test Mouse",
        Some("{B}"),
        "Creature - Mouse",
        None,
        Some("1"),
        Some("1"),
        None,
        None,
    )
    .expect("parse");
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::from_face("test-twin", face));
    catalog.add(CardDef::from_face("test-mouse", dies));
    let config = FormatConfig {
        player_count: 2,
        starting_life: Qty::from(20),
        starting_hand_size: 0,
        ..FormatConfig::default()
    };
    let mut game = Game::new(config, vec![vec![], vec![]], 42, Arc::new(catalog)).expect("game");
    game.stage = mtg_core::GameStage::Play;
    game.turn_number = 1;
    game.phase = mtg_core::Phase::PreCombatMain;
    game.step = mtg_core::Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);
    let twin = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-twin", PlayerId(0)),
        Qty::ONE,
        false,
        twin,
    );
    let mouse = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-mouse", PlayerId(0)),
        Qty::ONE,
        false,
        mouse,
    );
    game.record_battlefield_lki(mouse, ObjectState::new_card("test-mouse", PlayerId(0)));
    game.game_events.push(mtg_core::events::GameEvent {
        kind: mtg_core::events::GameEventKind::Death { object: mouse },
        qty: Qty::ONE,
    });
    game.battlefield.groups.retain(|g| g.id != mouse);
    game.collect_triggers();
    let Some(DecisionRequest::OrderTriggers { groups, .. }) = game.process_pending_triggers_apnap()
    else {
        panic!("expected an order triggers request");
    };
    let texts: Vec<&str> = groups.iter().map(|g| g.text.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            "Whenever a creature you control dies, you gain 2 life.",
            "Whenever a creature you control dies, you draw a card and lose 1 life.",
        ]
    );
    assert!(groups.iter().all(|g| g.source_name == "Test Twin"));
}

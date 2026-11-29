//! Rules tests for the Commander variant (rule 903). Every card here is invented.

use mtg_core::{
    CardDef, CommanderRules, Decision, DecisionRequest, FormatConfig, Game, GameStage, GroupId,
    ObjectState, PendingEvent, Phase, PlayerId, Qty, SeatDeck, SimpleCatalog, Step, TargetChoice,
    ZoneId, check_game_invariants,
};
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::mana::{ManaColor, ManaCost};
use std::sync::Arc;

fn catalog() -> Arc<SimpleCatalog> {
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::new(
        "test-forest",
        "Test Forest",
        vec![CardType::Land],
    ));
    for (id, name) in [
        ("test-captain", "Test Captain"),
        ("test-warden", "Test Warden"),
    ] {
        catalog.add(CardDef::from_face(
            id,
            CardFace {
                name: name.to_string(),
                card_types: vec![CardType::Creature],
                power: Some(3),
                toughness: Some(3),
                mana_cost: Some(ManaCost {
                    generic: 1,
                    green: 1,
                    ..ManaCost::default()
                }),
                ..Default::default()
            },
        ));
    }
    Arc::new(catalog)
}

fn commander_config(players: usize) -> FormatConfig {
    FormatConfig {
        player_count: players,
        starting_life: Qty::from(40),
        commander: Some(CommanderRules::default()),
        ..FormatConfig::default()
    }
}

fn seat(commanders: &[&str]) -> SeatDeck {
    SeatDeck {
        main: vec!["test-forest".to_string(); 60],
        commanders: commanders.iter().map(|c| c.to_string()).collect(),
        companion: None,
    }
}

/// A game in the first main phase of seat 0 with a commander for every seat.
fn game_with(players: usize, seat0: &[&str]) -> Game {
    let mut decks = vec![seat(seat0)];
    decks.extend((1..players).map(|_| seat(&["test-warden"])));
    let mut game = Game::new(commander_config(players), decks, 11, catalog()).expect("game");
    game.stage = GameStage::Play;
    game.turn_number = 1;
    game.phase = Phase::PreCombatMain;
    game.step = Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);
    game
}

fn command_zone_gid(game: &Game, commander: usize) -> GroupId {
    game.command
        .groups
        .iter()
        .find(|g| g.state.commander == Some(commander))
        .expect("commander is in the command zone")
        .id
}

fn give_mana(game: &mut Game, amount: u32) {
    game.players[0]
        .mana_pool
        .add(ManaColor::Green, &Qty::from(amount as i64));
}

/// Asks for the next request again after the test changed the game from outside, so the state-based
/// actions and the legal actions are worked out afresh.
fn fresh(game: &mut Game) -> DecisionRequest {
    game.pending_request = None;
    game.advance()
}

/// Casts the commander from the command zone and passes priority until the stack is empty.
fn cast_and_resolve(game: &mut Game, gid: GroupId) {
    fresh(game);
    game.submit(Decision::CastSpell { group_id: gid })
        .expect("cast the commander");
    for _ in 0..20 {
        match game.advance() {
            DecisionRequest::Priority { .. } => {
                game.submit(Decision::PassPriority).expect("pass");
                if game.stack.runs.is_empty() {
                    break;
                }
            }
            DecisionRequest::PayMana { .. } => {
                game.submit(Decision::PayMana { auto: true }).expect("pay");
            }
            other => panic!("unexpected request {other:?}"),
        }
    }
    fresh(game);
    assert!(game.stack.runs.is_empty());
}

fn battlefield_commander(game: &Game, commander: usize) -> Option<GroupId> {
    game.battlefield
        .groups
        .iter()
        .find(|g| g.state.commander == Some(commander))
        .map(|g| g.id)
}

fn can_cast(game: &mut Game, gid: GroupId) -> bool {
    fresh(game);
    game.legal_priority_actions(0)
        .contains(&mtg_core::decision::PriorityAction::CastSpell { group_id: gid })
}

#[test]
fn rule_903_6_commanders_start_face_up_in_the_command_zone() {
    let game = game_with(4, &["test-captain"]);
    assert_eq!(game.command.groups.len(), 4);
    for (seat, group) in game.command.groups.iter().enumerate() {
        assert_eq!(group.state.owner, PlayerId(seat));
        assert_eq!(group.state.commander, Some(seat));
        assert!(!group.state.face_down);
    }
    // The commander is not in the library or the opening hand.
    for player in &game.players {
        assert_eq!(player.library.total_count(), Qty::from(53));
        assert_eq!(player.hand.total_count(), Qty::from(7));
    }
    let view = game.seat_view(0);
    assert_eq!(view.command.len(), 4);
    assert_eq!(view.commanders.len(), 4);
    assert_eq!(view.commanders[0].card_id, "test-captain");
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_903_7_starting_life_comes_from_the_format() {
    let game = game_with(3, &["test-captain"]);
    for player in &game.players {
        assert_eq!(player.life, Qty::from(40));
    }
}

#[test]
fn rule_903_8_commander_tax_grows_with_each_cast() {
    let mut game = game_with(2, &["test-captain"]);
    let gid = command_zone_gid(&game, 0);
    assert!(
        game.castable_outside_hand_ids(0).contains(&gid),
        "the command zone card shows with the hand"
    );

    // First cast: the printed cost. One mana is not enough.
    give_mana(&mut game, 1);
    assert!(!can_cast(&mut game, gid));
    give_mana(&mut game, 1);
    cast_and_resolve(&mut game, gid);
    assert!(battlefield_commander(&game, 0).is_some());
    assert_eq!(game.commander_tax(0), 2);
    assert_eq!(game.seat_view(1).commanders[0].cast_count, 1);

    // Send it back to the command zone, then cast it again for the cost plus the tax.
    let bf = battlefield_commander(&game, 0).unwrap();
    game.apply_and_execute_event(PendingEvent::ZoneChange {
        object: bf,
        from: ZoneId::Battlefield,
        to: ZoneId::Hand(0),
        qty: Qty::ONE,
    });
    game.submit(Decision::ChooseCommandZone { move_it: true })
        .expect("to the command zone");
    let gid = command_zone_gid(&game, 0);
    give_mana(&mut game, 3);
    assert!(
        !can_cast(&mut game, gid),
        "three mana does not pay the cost and the tax"
    );
    give_mana(&mut game, 1);
    cast_and_resolve(&mut game, gid);
    assert_eq!(game.commander_tax(0), 4);
    assert_eq!(game.players[0].mana_pool.total(), Qty::ZERO);
    assert!(
        game.full_log()
            .iter()
            .any(|l| l.contains("Test Captain") && l.contains("extra"))
    );
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_903_9a_commander_in_graveyard_may_go_to_the_command_zone() {
    let mut game = game_with(2, &["test-captain"]);
    give_mana(&mut game, 2);
    let gid = command_zone_gid(&game, 0);
    cast_and_resolve(&mut game, gid);
    let bf = battlefield_commander(&game, 0).unwrap();
    game.apply_and_execute_event(PendingEvent::ZoneChange {
        object: bf,
        from: ZoneId::Battlefield,
        to: ZoneId::Graveyard(0),
        qty: Qty::ONE,
    });
    assert_eq!(game.players[0].graveyard.total_count(), Qty::ONE);
    assert_eq!(game.players[0].graveyard.runs[0].state.commander, Some(0));

    // The state-based action check asks the owner.
    let req = fresh(&mut game);
    let DecisionRequest::ChooseCommandZone {
        seat, commander, ..
    } = req
    else {
        panic!("expected a command zone question, got {req:?}");
    };
    assert_eq!((seat, commander), (0, 0));
    game.submit(Decision::ChooseCommandZone { move_it: true })
        .expect("answer");
    assert_eq!(game.players[0].graveyard.total_count(), Qty::ZERO);
    assert!(
        game.command
            .groups
            .iter()
            .any(|g| g.state.commander == Some(0))
    );
    assert!(
        game.full_log()
            .iter()
            .any(|l| l.contains("into the command zone"))
    );
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_903_9a_declining_leaves_the_commander_and_asks_once() {
    let mut game = game_with(2, &["test-captain"]);
    give_mana(&mut game, 2);
    let gid = command_zone_gid(&game, 0);
    cast_and_resolve(&mut game, gid);
    let bf = battlefield_commander(&game, 0).unwrap();
    game.apply_and_execute_event(PendingEvent::ZoneChange {
        object: bf,
        from: ZoneId::Battlefield,
        to: ZoneId::Exile,
        qty: Qty::ONE,
    });
    assert!(matches!(
        fresh(&mut game),
        DecisionRequest::ChooseCommandZone { .. }
    ));
    game.submit(Decision::ChooseCommandZone { move_it: false })
        .expect("decline");
    assert!(matches!(fresh(&mut game), DecisionRequest::Priority { .. }));
    assert!(
        game.exile
            .groups
            .iter()
            .any(|g| g.state.commander == Some(0)),
        "it stays in exile and keeps being a commander"
    );
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_903_9b_commander_going_to_hand_or_library_may_go_to_the_command_zone() {
    for to_library in [false, true] {
        let mut game = game_with(2, &["test-captain"]);
        give_mana(&mut game, 2);
        let gid = command_zone_gid(&game, 0);
        cast_and_resolve(&mut game, gid);
        let bf = battlefield_commander(&game, 0).unwrap();
        let to = if to_library {
            ZoneId::Library(0)
        } else {
            ZoneId::Hand(0)
        };
        game.apply_and_execute_event(PendingEvent::ZoneChange {
            object: bf,
            from: ZoneId::Battlefield,
            to,
            qty: Qty::ONE,
        });
        let Some(DecisionRequest::ChooseCommandZone { seat, zone, .. }) =
            game.pending_request.clone()
        else {
            panic!("expected a command zone question");
        };
        assert_eq!((seat, zone), (0, to));
        // Nothing moved yet.
        assert!(battlefield_commander(&game, 0).is_some());
        game.submit(Decision::ChooseCommandZone { move_it: false })
            .expect("decline");
        assert!(battlefield_commander(&game, 0).is_none());
        let kept = if to_library {
            game.players[0]
                .library
                .runs
                .iter()
                .any(|g| g.state.commander == Some(0))
        } else {
            game.players[0]
                .hand
                .groups
                .iter()
                .any(|g| g.state.commander == Some(0))
        };
        assert!(kept, "the designation survives the zone change");
        check_game_invariants(&game).unwrap();
    }

    let mut game = game_with(2, &["test-captain"]);
    give_mana(&mut game, 2);
    let gid = command_zone_gid(&game, 0);
    cast_and_resolve(&mut game, gid);
    let bf = battlefield_commander(&game, 0).unwrap();
    game.apply_and_execute_event(PendingEvent::ZoneChange {
        object: bf,
        from: ZoneId::Battlefield,
        to: ZoneId::Hand(0),
        qty: Qty::ONE,
    });
    game.submit(Decision::ChooseCommandZone { move_it: true })
        .expect("accept");
    assert!(
        game.command
            .groups
            .iter()
            .any(|g| g.state.commander == Some(0))
    );
    assert_eq!(game.players[0].hand.total_count(), Qty::from(7));
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_903_3_a_plain_copy_of_a_commander_card_never_merges_with_it() {
    let mut game = game_with(2, &["test-captain"]);
    give_mana(&mut game, 2);
    let gid = command_zone_gid(&game, 0);
    cast_and_resolve(&mut game, gid);
    let copy = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-captain", PlayerId(0)),
        Qty::ONE,
        false,
        copy,
    );
    assert_eq!(game.battlefield.groups.len(), 2);
    assert_eq!(
        game.battlefield
            .groups
            .iter()
            .filter(|g| g.state.commander.is_some())
            .count(),
        1
    );
    check_game_invariants(&game).unwrap();
}

fn commander_on_battlefield(game: &mut Game, seat: usize) -> GroupId {
    let gid = command_zone_gid(game, seat);
    let split_id = game.gen_group_id();
    let group = game.command.split_off(gid, &Qty::ONE, split_id).unwrap();
    let new_gid = game.gen_group_id();
    game.battlefield
        .insert(group.state, Qty::ONE, false, new_gid)
}

fn deal(game: &mut Game, source: GroupId, amount: i64, is_combat: bool) {
    game.apply_and_execute_event(PendingEvent::Damage {
        source,
        target: TargetChoice::Player(PlayerId(1)),
        amount: Qty::from(amount),
        is_combat,
        qty: Qty::ONE,
    });
}

#[test]
fn rule_903_10a_twenty_one_commander_damage_from_one_commander_loses() {
    let mut game = game_with(3, &["test-captain"]);
    let source = commander_on_battlefield(&mut game, 0);
    // Damage that is not combat damage does not count.
    deal(&mut game, source, 5, false);
    deal(&mut game, source, 20, true);
    fresh(&mut game);
    assert!(!game.players[1].lost, "20 combat damage is not enough");
    assert_eq!(
        game.seat_view(2).commanders[0].damage_taken[1],
        Qty::from(20)
    );
    deal(&mut game, source, 1, true);
    fresh(&mut game);
    assert!(game.players[1].lost);
    assert!(
        game.full_log()
            .iter()
            .any(|l| l.contains("Seat 2 lost") && l.contains("commander"))
    );
    // The game goes on with two players.
    assert!(!game.players[0].lost && !game.players[2].lost);
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_903_10a_damage_from_different_commanders_is_counted_apart() {
    let mut game = game_with(3, &["test-captain"]);
    let first = commander_on_battlefield(&mut game, 0);
    let second = commander_on_battlefield(&mut game, 2);
    deal(&mut game, first, 15, true);
    deal(&mut game, second, 15, true);
    fresh(&mut game);
    assert!(!game.players[1].lost);
    assert_eq!(game.players[1].life, Qty::from(10));
}

#[test]
fn a_format_without_commander_rules_has_no_commander_damage_loss() {
    let mut game = game_with(2, &["test-captain"]);
    game.config.commander = None;
    let source = commander_on_battlefield(&mut game, 0);
    deal(&mut game, source, 30, true);
    fresh(&mut game);
    assert!(!game.players[1].lost);
}

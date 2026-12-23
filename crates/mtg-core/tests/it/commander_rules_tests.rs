use mtg_core::{
    AttackTarget, CardDef, CommanderId, CommanderRules, Decision, DecisionRequest, FormatConfig,
    Game, GameStage, GroupId, ObjectState, PendingEvent, Phase, PlayerId, Qty, SeatDeck,
    SimpleCatalog, Step, TargetChoice, ZoneId, check_game_invariants,
};
use mtg_ir::ability::{Ability, StaticAbility};
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::filter::Filter;
use mtg_ir::mana::{Color, ManaColor, ManaCost};
use mtg_ir::replacement::{ReplacementEffect, ReplacementKind};
use mtg_ir::zone::ZoneKind;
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
    for (id, name, to) in [
        ("test-void", "Test Void", ZoneKind::Exile),
        ("test-recall", "Test Recall", ZoneKind::Hand),
    ] {
        catalog.add(CardDef::from_face(
            id,
            CardFace {
                name: name.to_string(),
                card_types: vec![CardType::Enchantment],
                abilities: vec![Ability::Static(StaticAbility {
                    filter: Filter::SelfRef,
                    modifications: Vec::new(),
                    condition: None,
                    replacement: Some(ReplacementEffect {
                        is_self: false,
                        condition: None,
                        kind: ReplacementKind::ZoneChange {
                            filter: None,
                            from: None,
                            to: ZoneKind::Graveyard,
                            replacement_to: to,
                            delayed: None,
                        },
                    }),
                })],
                ..CardFace::default()
            },
        ));
    }
    catalog.add(CardDef::from_face(
        "test-hero",
        CardFace {
            name: "Test Hero".to_string(),
            card_types: vec![CardType::Creature],
            supertypes: vec![mtg_ir::card_type::SuperType::Legendary],
            power: Some(2),
            toughness: Some(2),
            ..Default::default()
        },
    ));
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
        commander_colors: Vec::new(),
        companion: None,
        sideboard: Vec::new(),
        stickers: Vec::new(),
        circled: Vec::new(),
        attraction_lights: Vec::new(),
    }
}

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
        .find(|g| g.state.commander == Some(CommanderId(commander)))
        .expect("commander is in the command zone")
        .id
}

fn give_mana(game: &mut Game, amount: u32) {
    game.players[0]
        .mana_pool
        .add(ManaColor::Green, &Qty::from(amount as i64));
}

fn fresh_request(game: &mut Game) -> DecisionRequest {
    game.pending_request = None;
    game.advance()
}

fn cast_and_resolve(game: &mut Game, gid: GroupId) {
    fresh_request(game);
    game.submit(Decision::CastSpell { group_id: gid })
        .expect("cast the commander");
    for _ in 0..20 {
        match game.advance() {
            DecisionRequest::Priority { .. } => {
                game.submit(Decision::PassPriority).expect("pass");
                if game.stack.is_empty() {
                    break;
                }
            }
            DecisionRequest::PayMana { .. } => {
                game.submit(Decision::PayMana { auto: true }).expect("pay");
            }
            other => panic!("unexpected request {other:?}"),
        }
    }
    fresh_request(game);
    assert!(game.stack.is_empty());
}

fn battlefield_commander(game: &Game, commander: usize) -> Option<GroupId> {
    game.battlefield
        .groups
        .iter()
        .find(|g| g.state.commander == Some(CommanderId(commander)))
        .map(|g| g.id)
}

fn can_cast(game: &mut Game, gid: GroupId) -> bool {
    fresh_request(game);
    game.legal_priority_actions(0)
        .contains(&mtg_core::decision::PriorityAction::CastSpell { group_id: gid })
}

#[test]
fn rule_903_6_commanders_start_face_up_in_the_command_zone() {
    let game = game_with(4, &["test-captain"]);
    assert_eq!(game.command.groups.len(), 4);
    for (seat, group) in game.command.groups.iter().enumerate() {
        assert_eq!(group.state.owner, PlayerId(seat));
        assert_eq!(group.state.commander, Some(CommanderId(seat)));
        assert!(!group.state.face_down);
    }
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

    give_mana(&mut game, 1);
    assert!(!can_cast(&mut game, gid));
    give_mana(&mut game, 1);
    cast_and_resolve(&mut game, gid);
    assert!(battlefield_commander(&game, 0).is_some());
    assert_eq!(game.commander_tax(CommanderId(0)), 2);
    assert_eq!(game.seat_view(1).commanders[0].cast_count, 1);

    let bf = battlefield_commander(&game, 0).unwrap();
    game.apply_and_execute_event(PendingEvent::ZoneChange {
        under: None,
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
    assert_eq!(game.commander_tax(CommanderId(0)), 4);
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
        under: None,
        object: bf,
        from: ZoneId::Battlefield,
        to: ZoneId::Graveyard(0),
        qty: Qty::ONE,
    });
    assert_eq!(game.players[0].graveyard.total_count(), Qty::ONE);
    assert_eq!(
        game.players[0].graveyard.top().unwrap().state.commander,
        Some(CommanderId(0))
    );

    let req = fresh_request(&mut game);
    let DecisionRequest::ChooseCommandZone {
        seat, commander, ..
    } = req
    else {
        panic!("expected a command zone question, got {req:?}");
    };
    assert_eq!((seat, commander), (0, CommanderId(0)));
    game.submit(Decision::ChooseCommandZone { move_it: true })
        .expect("answer");
    assert_eq!(game.players[0].graveyard.total_count(), Qty::ZERO);
    assert!(
        game.command
            .groups
            .iter()
            .any(|g| g.state.commander == Some(CommanderId(0)))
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
        under: None,
        object: bf,
        from: ZoneId::Battlefield,
        to: ZoneId::Exile,
        qty: Qty::ONE,
    });
    assert!(matches!(
        fresh_request(&mut game),
        DecisionRequest::ChooseCommandZone { .. }
    ));
    game.submit(Decision::ChooseCommandZone { move_it: false })
        .expect("decline");
    assert!(matches!(
        fresh_request(&mut game),
        DecisionRequest::Priority { .. }
    ));
    assert!(
        game.exile
            .groups
            .iter()
            .any(|g| g.state.commander == Some(CommanderId(0))),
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
            under: None,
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
        assert!(battlefield_commander(&game, 0).is_some());
        game.submit(Decision::ChooseCommandZone { move_it: false })
            .expect("decline");
        assert!(battlefield_commander(&game, 0).is_none());
        let kept = if to_library {
            game.players[0]
                .library
                .iter_top_to_bottom()
                .any(|g| g.state.commander == Some(CommanderId(0)))
        } else {
            game.players[0]
                .hand
                .groups
                .iter()
                .any(|g| g.state.commander == Some(CommanderId(0)))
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
        under: None,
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
            .any(|g| g.state.commander == Some(CommanderId(0)))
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
        mtg_core::PilePin::Unpinned,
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
        .insert(group.state, Qty::ONE, mtg_core::PilePin::Unpinned, new_gid)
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
    deal(&mut game, source, 5, false);
    deal(&mut game, source, 20, true);
    fresh_request(&mut game);
    assert!(!game.players[1].lost, "20 combat damage is not enough");
    assert_eq!(
        game.seat_view(2).commanders[0].damage_taken[1],
        Qty::from(20)
    );
    deal(&mut game, source, 1, true);
    fresh_request(&mut game);
    assert!(game.players[1].lost);
    assert!(
        game.full_log()
            .iter()
            .any(|l| l.contains("Seat 2 lost") && l.contains("commander"))
    );
    assert!(!game.players[0].lost && !game.players[2].lost);
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_903_10a_combat_damage_from_attacking_commander_records_and_loses() {
    let mut game = game_with(3, &["test-captain"]);
    let source = commander_on_battlefield(&mut game, 0);
    game.modify_battlefield_state(source, &Qty::ONE, |state| {
        state
            .counters
            .insert(mtg_ir::obj_ref::CounterKind::P1P1, Qty::from(18));
    });
    game.step = Step::DeclareAttackers;
    game.priority_player = None;
    let req = fresh_request(&mut game);
    let DecisionRequest::DeclareAttackers { .. } = req else {
        panic!("expected DeclareAttackers, got {req:?}");
    };
    game.submit(Decision::DeclareAttackers {
        attacks: vec![(source, Qty::ONE, AttackTarget::Player(1))],
        bands: Vec::new(),
    })
    .expect("declare attack on Seat 2");

    for _ in 0..30 {
        if game.players[1].lost {
            break;
        }
        match fresh_request(&mut game) {
            DecisionRequest::Priority { .. } => {
                game.submit(Decision::PassPriority).expect("pass");
            }
            DecisionRequest::DeclareBlockers { .. } => {
                game.submit(Decision::DeclareBlockers { blocks: Vec::new() })
                    .expect("no blockers");
            }
            _ => {}
        }
    }
    assert!(
        game.players[1].lost,
        "Seat 2 must lose to 21 commander damage"
    );
    assert_eq!(
        game.seat_view(2).commanders[0].damage_taken[1],
        Qty::from(21)
    );
    check_game_invariants(&game).unwrap();
}

#[test]
fn rule_903_10a_damage_from_different_commanders_is_counted_apart() {
    let mut game = game_with(3, &["test-captain"]);
    let first = commander_on_battlefield(&mut game, 0);
    let second = commander_on_battlefield(&mut game, 2);
    deal(&mut game, first, 15, true);
    deal(&mut game, second, 15, true);
    fresh_request(&mut game);
    assert!(!game.players[1].lost);
    assert_eq!(game.players[1].life, Qty::from(10));
}

#[test]
fn a_format_without_commander_rules_has_no_commander_damage_loss() {
    let mut game = game_with(2, &["test-captain"]);
    game.config.commander = None;
    let source = commander_on_battlefield(&mut game, 0);
    deal(&mut game, source, 30, true);
    fresh_request(&mut game);
    assert!(!game.players[1].lost);
}

#[test]
fn rule_702_124d_partner_commanders_have_their_own_tax_and_damage() {
    let mut game = game_with(2, &["test-captain", "test-warden"]);
    assert_eq!(game.command.groups.len(), 3);
    let first = command_zone_gid(&game, 0);
    let second = command_zone_gid(&game, 1);

    give_mana(&mut game, 2);
    cast_and_resolve(&mut game, first);
    assert_eq!(game.commander_tax(CommanderId(0)), 2);
    assert_eq!(
        game.commander_tax(CommanderId(1)),
        0,
        "the other commander ignores how often this one was cast"
    );

    give_mana(&mut game, 2);
    cast_and_resolve(&mut game, second);
    assert_eq!(game.players[0].mana_pool.total(), Qty::ZERO);
    assert_eq!(game.commander_tax(CommanderId(1)), 2);

    let a = battlefield_commander(&game, 0).unwrap();
    let b = battlefield_commander(&game, 1).unwrap();
    deal(&mut game, a, 12, true);
    deal(&mut game, b, 12, true);
    fresh_request(&mut game);
    assert!(!game.players[1].lost);
    let view = game.seat_view(1);
    assert_eq!(view.commanders.len(), 3);
    assert_eq!(view.commanders[0].damage_taken[1], Qty::from(12));
    assert_eq!(view.commanders[1].damage_taken[1], Qty::from(12));
    deal(&mut game, b, 9, true);
    fresh_request(&mut game);
    assert!(game.players[1].lost);
    check_game_invariants(&game).unwrap();
}

fn game_with_companion() -> Game {
    let mut decks = vec![seat(&[]), seat(&[])];
    decks[0].companion = Some("test-warden".to_string());
    let mut game = Game::new(
        FormatConfig {
            player_count: 2,
            ..FormatConfig::default()
        },
        decks,
        3,
        catalog(),
    )
    .expect("game");
    game.stage = GameStage::Play;
    game.turn_number = 1;
    game.phase = Phase::PreCombatMain;
    game.step = Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);
    game
}

fn companion_actions(game: &mut Game) -> Vec<mtg_core::decision::PriorityAction> {
    fresh_request(game);
    game.legal_priority_actions(0)
        .into_iter()
        .filter(|a| matches!(a, mtg_core::decision::PriorityAction::TakeCompanion { .. }))
        .collect()
}

#[test]
fn rule_702_139a_companion_stays_outside_the_game_until_taken() {
    let mut game = game_with_companion();
    assert_eq!(game.outside_game.groups.len(), 1);
    assert!(game.battlefield.groups.is_empty());
    assert_eq!(game.players[0].hand.total_count(), Qty::from(7));
    assert_eq!(game.seat_view(1).outside_game.len(), 1);
    let companion = game.outside_game.groups[0].id;
    assert!(
        game.seat_view(0).players[0]
            .castable_outside_hand
            .contains(&companion)
    );
    check_game_invariants(&game).unwrap();

    assert!(companion_actions(&mut game).is_empty());
    let actions = game.legal_priority_actions(0);
    assert!(
        game.blocked_cards(0, &actions)
            .iter()
            .any(|b| b.group_id == companion)
    );

    give_mana(&mut game, 3);
    let actions = companion_actions(&mut game);
    assert_eq!(
        actions,
        vec![mtg_core::decision::PriorityAction::TakeCompanion {
            group_id: companion
        }]
    );
    game.submit(Decision::TakeCompanion {
        group_id: companion,
    })
    .expect("take the companion");
    assert!(game.outside_game.groups.is_empty());
    assert_eq!(game.players[0].hand.total_count(), Qty::from(8));
    assert_eq!(game.players[0].mana_pool.total(), Qty::ZERO);
    assert!(
        game.stack.is_empty(),
        "a special action does not use the stack"
    );
    assert!(
        game.full_log()
            .iter()
            .any(|l| l.contains("companion Test Warden"))
    );
    check_game_invariants(&game).unwrap();

    give_mana(&mut game, 3);
    assert!(companion_actions(&mut game).is_empty());
    assert!(
        game.seat_view(0).players[0]
            .castable_outside_hand
            .is_empty()
    );
}

#[test]
fn rule_116_2g_companion_only_in_a_main_phase_with_an_empty_stack_on_your_turn() {
    let mut game = game_with_companion();
    give_mana(&mut game, 3);
    assert_eq!(companion_actions(&mut game).len(), 1);

    game.step = Step::Upkeep;
    game.phase = Phase::Beginning;
    assert!(companion_actions(&mut game).is_empty());

    game.step = Step::PreCombatMain;
    game.phase = Phase::PreCombatMain;
    game.active_player = 1;
    assert!(companion_actions(&mut game).is_empty());
    game.active_player = 0;

    game.step = Step::PostCombatMain;
    game.phase = Phase::PostCombatMain;
    assert_eq!(companion_actions(&mut game).len(), 1);

    let id = game.gen_group_id();
    game.stack.push_top(mtg_core::Group::new(
        id,
        Qty::ONE,
        ObjectState::new_card("test-warden", PlayerId(1)),
    ));
    assert!(companion_actions(&mut game).is_empty());
}

#[test]
fn rule_116_2g_a_companion_decision_without_the_action_is_refused() {
    let mut game = game_with_companion();
    let companion = game.outside_game.groups[0].id;
    fresh_request(&mut game);
    assert!(
        game.submit(Decision::TakeCompanion {
            group_id: companion
        })
        .is_err(),
        "no mana"
    );
}

#[test]
fn invariants_catch_a_broken_commander_designation() {
    let mut game = game_with(2, &["test-captain"]);
    check_game_invariants(&game).unwrap();
    let gid = game.gen_group_id();
    let mut state = ObjectState::new_card("test-captain", PlayerId(0));
    state.commander = Some(CommanderId(0));
    game.battlefield
        .insert(state, Qty::ONE, mtg_core::PilePin::Unpinned, gid);
    assert!(check_game_invariants(&game).is_err());
}

#[test]
fn invariants_catch_a_player_who_left_but_still_owns_objects() {
    let mut game = game_with(3, &[]);
    game.submit(Decision::Concede { seat: 2 }).expect("concede");
    check_game_invariants(&game).unwrap();
    let gid = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-forest", PlayerId(2)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        gid,
    );
    assert!(check_game_invariants(&game).is_err());
}

#[test]
fn a_replay_file_without_the_new_fields_still_replays() {
    let mut game = Game::new(
        FormatConfig::default(),
        SeatDeck::from_mains(vec![vec!["test-forest".to_string(); 40]; 2]),
        9,
        catalog(),
    )
    .expect("game");
    for _ in 0..3 {
        let req = game.advance();
        if let DecisionRequest::Mulligan { .. } = req {
            game.submit(Decision::Keep).unwrap();
        }
    }
    let file = game.to_replay_file();
    let mut value = serde_json::to_value(&file).unwrap();
    let object = value.as_object_mut().unwrap();
    object.remove("commanders");
    object.remove("companions");
    let config = object.get_mut("config").unwrap().as_object_mut().unwrap();
    for key in ["freeMulligan", "attackMultiplePlayers", "commander"] {
        config.remove(key);
    }
    let old: mtg_core::ReplayFile = serde_json::from_value(value).expect("old file loads");
    assert!(old.commanders.is_empty() && old.companions.is_empty());
    let replayed = mtg_core::replay(&old, catalog(), None).expect("replays");
    assert_eq!(replayed.decision_log, game.decision_log);
    assert_eq!(
        replayed.players[0].hand.total_count(),
        game.players[0].hand.total_count()
    );
}

#[test]
fn a_replay_file_with_commanders_and_a_companion_replays() {
    let mut decks = vec![seat(&["test-captain"]), seat(&[])];
    decks[1].companion = Some("test-warden".to_string());
    let mut game = Game::new(commander_config(2), decks, 21, catalog()).expect("game");
    for _ in 0..3 {
        if let DecisionRequest::Mulligan { .. } = game.advance() {
            game.submit(Decision::Keep).unwrap();
        }
    }
    let file = game.to_replay_file();
    assert_eq!(file.commanders[0], vec!["test-captain".to_string()]);
    let json = serde_json::to_string(&file).unwrap();
    let back: mtg_core::ReplayFile = serde_json::from_str(&json).unwrap();
    assert_eq!(back, file);
    let replayed = mtg_core::replay(&back, catalog(), None).expect("replays");
    assert_eq!(replayed.command.groups.len(), 1);
    assert_eq!(replayed.outside_game.groups.len(), 1);
}

#[test]
fn rule_903_9b_a_commander_drawn_from_the_library_may_go_to_the_command_zone() {
    for move_it in [false, true] {
        let mut game = game_with(2, &["test-captain"]);
        let gid = command_zone_gid(&game, 0);
        let group = game
            .command
            .split_off(gid, &Qty::ONE, gid)
            .expect("commander");
        game.players[0].library.push_top(group);
        let hand_before = game.players[0].hand.total_count();
        let library_before = game.players[0].library.total_count();

        game.draw_cards(0, 2);
        let Some(DecisionRequest::ChooseCommandZone { seat, zone, .. }) =
            game.pending_request.clone()
        else {
            panic!(
                "expected a command zone question, got {:?}",
                game.pending_request
            );
        };
        assert_eq!((seat, zone), (0, ZoneId::Hand(0)));
        assert_eq!(game.players[0].library.total_count(), library_before);

        game.submit(Decision::ChooseCommandZone { move_it })
            .expect("answer");
        let in_hand = game.players[0]
            .hand
            .groups
            .iter()
            .any(|g| g.state.commander == Some(CommanderId(0)));
        let in_command = game
            .command
            .groups
            .iter()
            .any(|g| g.state.commander == Some(CommanderId(0)));
        assert_eq!(in_hand, !move_it);
        assert_eq!(in_command, move_it);
        let drawn = if move_it { 1 } else { 2 };
        assert_eq!(
            game.players[0].hand.total_count(),
            &hand_before + &Qty::from(drawn)
        );
        assert_eq!(game.players[0].cards_drawn_this_turn, 2);
        check_game_invariants(&game).unwrap();
    }
}

#[test]
fn rule_903_4b_a_replay_keeps_the_color_chosen_for_a_commander() {
    let mut cards = SimpleCatalog::new();
    cards.add(CardDef::new(
        "test-forest",
        "Test Forest",
        vec![CardType::Land],
    ));
    cards.add(CardDef::from_face(
        "test-piper",
        CardFace {
            name: "Test Piper".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(3),
            toughness: Some(3),
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::SelfRef,
                modifications: vec![ContinuousModification::ChooseColorBeforeGame],
                condition: None,
                replacement: None,
            })],
            ..Default::default()
        },
    ));
    let cards = Arc::new(cards);
    let piper = SeatDeck {
        commander_colors: vec![Some(Color::Blue)],
        ..seat(&["test-piper"])
    };
    let mut game = Game::new(
        commander_config(2),
        vec![piper, seat(&["test-piper"])],
        11,
        cards.clone(),
    )
    .expect("game");
    game.advance();
    assert_eq!(game.commander_color_identity[0], Some(vec![Color::Blue]));

    let again = mtg_core::replay(&game.to_replay_file(), cards, None).expect("replay");
    assert_eq!(
        again.commander_color_identity,
        game.commander_color_identity
    );
}

#[test]
fn rule_704_5j_the_legend_rule_puts_away_every_other_legend_after_a_replacement_choice() {
    let mut game = game_with(2, &["test-captain"]);
    for redirect in ["test-void", "test-recall"] {
        let gid = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card(redirect, PlayerId(0)),
            Qty::ONE,
            mtg_core::PilePin::Unpinned,
            gid,
        );
    }
    let keep = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-hero", PlayerId(0)),
        Qty::ONE,
        mtg_core::PilePin::Unpinned,
        keep,
    );
    let mut legends = Vec::new();
    for tapped in [true, false] {
        let mut state = ObjectState::new_card("test-hero", PlayerId(0));
        state.tapped = tapped;
        state.summoning_sick = !tapped;
        let gid = game.gen_group_id();
        legends.push(
            game.battlefield
                .insert(state, Qty::ONE, mtg_core::PilePin::Unpinned, gid),
        );
    }

    let DecisionRequest::ChooseLegend { options, .. } = fresh_request(&mut game) else {
        panic!("the legend rule asks which legend to keep");
    };
    assert_eq!(options.len(), 3);
    game.submit(Decision::ChooseLegend { keep }).expect("keep");
    assert!(matches!(
        game.advance(),
        DecisionRequest::ChooseReplacement { .. }
    ));
    game.submit(Decision::ChooseReplacement { option_index: 0 })
        .expect("first replacement");
    while let DecisionRequest::ChooseReplacement { .. } = game.advance() {
        game.submit(Decision::ChooseReplacement { option_index: 0 })
            .expect("next replacement");
    }

    let next = game.advance();
    assert!(matches!(next, DecisionRequest::Priority { .. }), "{next:?}");
    let heroes: Vec<GroupId> = game
        .battlefield
        .groups
        .iter()
        .filter(|g| g.state.kind == mtg_core::ObjectKind::Card("test-hero".to_string()))
        .map(|g| g.id)
        .collect();
    assert_eq!(heroes, vec![keep]);
    check_game_invariants(&game).unwrap();
}

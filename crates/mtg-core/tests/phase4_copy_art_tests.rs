//! Rule 707.2: every copy shows the art of what it copies, along every path that makes a copy.

use mtg_core::copy::ArtSource;
use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, GameStage, Group, GroupId,
    ObjectKind, ObjectState, PlayerId, Qty, SimpleCatalog, TargetChoice, TokenDef,
};
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::replacement::{ReplacementEffect, ReplacementKind};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{PlayerFilter, StepPattern, Trigger, TriggeredAbility};
use mtg_ir::{Ability, CardFace, StaticAbility};
use std::sync::Arc;

fn creature_face(name: &str) -> CardFace {
    CardFace {
        name: name.to_string(),
        card_types: vec![CardType::Creature],
        power: Some(2),
        toughness: Some(2),
        ..CardFace::default()
    }
}

fn token_copy_effect(count: i64, exceptions: Vec<ContinuousModification>) -> Effect {
    Effect::CreateTokenCopy {
        target: TargetSpec::new(
            TargetFilter::Permanent(Filter::HasType(CardType::Creature)),
            1,
        ),
        count: Value::Fixed(Qty::from(count)),
        exceptions,
        player: PlayerRef::You,
    }
}

fn catalog() -> SimpleCatalog {
    let mut cat = SimpleCatalog::new();
    cat.add(CardDef::from_face("test-bear", creature_face("Test Bear")));
    cat.add(CardDef::from_face(
        "test-copier",
        CardFace {
            name: "Test Copier".to_string(),
            card_types: vec![CardType::Sorcery],
            abilities: vec![Ability::Spell(vec![token_copy_effect(1, Vec::new())])],
            ..CardFace::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-swift-copier",
        CardFace {
            name: "Test Swift Copier".to_string(),
            card_types: vec![CardType::Sorcery],
            abilities: vec![Ability::Spell(vec![token_copy_effect(
                1,
                vec![ContinuousModification::AddKeyword(KeywordId::Haste)],
            )])],
            ..CardFace::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-swarm-copier",
        CardFace {
            name: "Test Swarm Copier".to_string(),
            card_types: vec![CardType::Sorcery],
            abilities: vec![Ability::Spell(vec![token_copy_effect(3, Vec::new())])],
            ..CardFace::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-loom",
        CardFace {
            name: "Test Loom".to_string(),
            card_types: vec![CardType::Enchantment],
            abilities: vec![Ability::Triggered(TriggeredAbility {
                trigger: Trigger::Phase {
                    step: StepPattern::BeginningOfUpkeep,
                    whose: PlayerFilter::You,
                },
                effects: vec![token_copy_effect(1, Vec::new())],
                optional: false,
                intervening_if: None,
                limit: None,
            })],
            ..CardFace::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-mimic",
        CardFace {
            name: "Test Mimic".to_string(),
            card_types: vec![CardType::Creature],
            power: Some(0),
            toughness: Some(0),
            abilities: vec![Ability::Static(StaticAbility {
                filter: Filter::SelfRef,
                modifications: Vec::new(),
                condition: None,
                replacement: Some(ReplacementEffect {
                    is_self: true,
                    kind: ReplacementKind::EntersAsCopy {
                        filter: Some(Filter::HasType(CardType::Creature)),
                        exceptions: Vec::new(),
                    },
                    condition: None,
                }),
            })],
            ..CardFace::default()
        },
    ));
    cat.add(CardDef::from_face(
        "test-fork",
        CardFace {
            name: "Test Fork".to_string(),
            card_types: vec![CardType::Instant],
            abilities: vec![Ability::Spell(vec![Effect::CopySpell {
                target: Affected::Target(TargetSpec::new(
                    TargetFilter::Spell(Filter::HasType(CardType::Creature)),
                    1,
                )),
                choose_new_targets: false,
            }])],
            ..CardFace::default()
        },
    ));
    cat
}

fn setup() -> Game {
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
        Arc::new(catalog()),
    )
    .expect("game");
    game.stage = GameStage::Play;
    game.turn_number = 1;
    game.phase = mtg_core::Phase::PreCombatMain;
    game.step = mtg_core::Step::PreCombatMain;
    game.active_player = 0;
    game.priority_player = Some(0);
    game
}

fn put_card(game: &mut Game, card: &str) -> GroupId {
    let id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card(card, PlayerId(0)),
        Qty::ONE,
        false,
        id,
    );
    id
}

fn spirit_token() -> TokenDef {
    let mut token = TokenDef::new("Test Spirit", vec![CardType::Creature], Some(1), Some(1));
    token.source = Some("test-copier".to_string());
    token
}

fn put_token(game: &mut Game, token: TokenDef) -> GroupId {
    let id = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_token(token, PlayerId(0)),
        Qty::ONE,
        false,
        id,
    );
    id
}

/// Casts a sorcery at a target and lets it resolve.
fn cast_at(game: &mut Game, spell: &str, target: GroupId) {
    let id = game.gen_group_id();
    let mut state = ObjectState::new_card(spell, PlayerId(0));
    state.targets = vec![TargetChoice::Object(target)];
    game.stack.push_top(Group::new(id, Qty::ONE, state));
    game.resolve_top_of_stack();
}

fn card_art(id: &str) -> ArtSource {
    ArtSource::Card {
        oracle_id: id.to_string(),
        face: 0,
    }
}

/// The groups that are tokens now, in order of arrival.
fn tokens(game: &Game) -> Vec<(GroupId, Qty)> {
    game.battlefield
        .groups
        .iter()
        .filter(|g| matches!(g.state.kind, ObjectKind::Token(_)))
        .map(|g| (g.id, g.qty.clone()))
        .collect()
}

/// The art that the view of each seat, and the full view, show for a permanent.
fn views_show(game: &Game, id: GroupId) -> Vec<Option<ArtSource>> {
    let mut shown: Vec<Option<ArtSource>> = (0..2)
        .map(|seat| {
            game.seat_view(seat)
                .battlefield
                .iter()
                .find(|g| g.id == id)
                .and_then(|g| g.state.art_source.clone())
        })
        .collect();
    shown.push(
        game.full_view()
            .battlefield
            .iter()
            .find(|g| g.id == id)
            .and_then(|g| g.state.art_source.clone()),
    );
    shown
}

fn assert_art(game: &Game, id: GroupId, art: &ArtSource) {
    for (i, shown) in views_show(game, id).into_iter().enumerate() {
        assert_eq!(shown.as_ref(), Some(art), "view {i}");
    }
}

#[test]
fn token_copy_of_a_card_shows_the_card_art_even_after_the_card_leaves() {
    let mut game = setup();
    let bear = put_card(&mut game, "test-bear");
    cast_at(&mut game, "test-copier", bear);
    let made = tokens(&game);
    assert_eq!(made.len(), 1);
    let copy = made[0].0;
    assert_art(&game, copy, &card_art("test-bear"));
    // The original shows its own art, so its view says nothing extra.
    assert_eq!(views_show(&game, bear), vec![None, None, None]);

    // The copy keeps the art when the original has left the battlefield.
    game.battlefield.groups.retain(|g| g.id != bear);
    game.bump_characteristics_generation();
    assert_art(&game, copy, &card_art("test-bear"));
}

#[test]
fn token_copy_of_a_token_shows_the_art_of_that_token() {
    let mut game = setup();
    let spirit = put_token(&mut game, spirit_token());
    assert_eq!(views_show(&game, spirit), vec![None, None, None]);
    cast_at(&mut game, "test-copier", spirit);
    let copy = tokens(&game)
        .into_iter()
        .map(|(id, _)| id)
        .find(|id| *id != spirit)
        .expect("a copy of the token");
    let own = ArtSource::Token(Box::new(spirit_token()));
    assert_art(&game, copy, &own);

    // A copy of that copy shows the art of the first token, not the art of a copy of it. It
    // is a token of the same kind, so it joins the pile.
    cast_at(&mut game, "test-copier", copy);
    let piles: Vec<_> = tokens(&game)
        .into_iter()
        .filter(|(id, _)| *id != spirit)
        .collect();
    assert_eq!(piles.len(), 1);
    assert_eq!(piles[0].1, Qty::from(2));
    assert_art(&game, piles[0].0, &own);
    // The copies still show the first token after that token leaves.
    game.battlefield.groups.retain(|g| g.id != spirit);
    game.bump_characteristics_generation();
    assert_art(&game, piles[0].0, &own);
}

#[test]
fn token_copy_of_a_token_copy_of_a_card_shows_the_card_art() {
    let mut game = setup();
    let bear = put_card(&mut game, "test-bear");
    cast_at(&mut game, "test-copier", bear);
    let copy = tokens(&game)[0].0;
    cast_at(&mut game, "test-copier", copy);
    let made = tokens(&game);
    assert_eq!(made.len(), 1, "a copy of a copy is a copy of the bear");
    assert_eq!(made[0].1, Qty::from(2));
    assert_art(&game, made[0].0, &card_art("test-bear"));
}

#[test]
fn token_copy_with_an_exception_shows_the_copied_art() {
    let mut game = setup();
    let bear = put_card(&mut game, "test-bear");
    cast_at(&mut game, "test-swift-copier", bear);
    let copy = tokens(&game)[0].0;
    let chars = game.compute_characteristics(game.battlefield.find(copy).expect("copy"));
    assert!(chars.keywords.contains(&KeywordId::Haste), "the exception");
    assert_art(&game, copy, &card_art("test-bear"));
}

#[test]
fn a_pile_of_copies_keeps_the_art() {
    let mut game = setup();
    let bear = put_card(&mut game, "test-bear");
    cast_at(&mut game, "test-swarm-copier", bear);
    let made = tokens(&game);
    assert_eq!(made.len(), 1, "one counted pile");
    assert_eq!(made[0].1, Qty::from(3));
    assert_art(&game, made[0].0, &card_art("test-bear"));

    // Another copy of the same creature joins the pile, since the art is the same.
    cast_at(&mut game, "test-swarm-copier", bear);
    let made = tokens(&game);
    assert_eq!(made.len(), 1, "the same copies stay one pile");
    assert_eq!(made[0].1, Qty::from(6));
}

#[test]
fn copies_of_different_creatures_do_not_share_a_pile() {
    let mut game = setup();
    let bear = put_card(&mut game, "test-bear");
    let spirit = put_token(&mut game, spirit_token());
    cast_at(&mut game, "test-copier", bear);
    cast_at(&mut game, "test-copier", spirit);
    let copies: Vec<_> = tokens(&game)
        .into_iter()
        .filter(|(id, _)| *id != spirit)
        .collect();
    assert_eq!(copies.len(), 2);
}

#[test]
fn a_permanent_that_enters_as_a_copy_of_a_token_copy_shows_the_card_art() {
    let mut game = setup();
    let bear = put_card(&mut game, "test-bear");
    cast_at(&mut game, "test-copier", bear);
    let copy = tokens(&game)[0].0;

    let stack_id = game.gen_group_id();
    game.stack.push_top(Group::new(
        stack_id,
        Qty::ONE,
        ObjectState::new_card("test-mimic", PlayerId(0)),
    ));
    game.resolve_top_of_stack();
    assert!(matches!(
        game.pending_request,
        Some(DecisionRequest::ChooseCopy { .. })
    ));
    game.submit(Decision::ChooseCopy { choice: Some(copy) })
        .expect("choose the token copy");
    let mimic = game
        .battlefield
        .groups
        .iter()
        .find(|g| matches!(&g.state.kind, ObjectKind::Card(id) if id == "test-mimic"))
        .map(|g| g.id)
        .expect("mimic");
    assert_art(&game, mimic, &card_art("test-bear"));
}

#[test]
fn a_copy_made_at_the_beginning_of_upkeep_shows_the_copied_art() {
    let mut game = setup();
    let bear = put_card(&mut game, "test-bear");
    put_card(&mut game, "test-loom");
    game.step = mtg_core::Step::Upkeep;
    game.check_step_triggers(mtg_core::Step::Upkeep);
    assert_eq!(game.pending_triggers.len(), 1);
    let _ = game.process_pending_triggers_apnap();
    if matches!(
        game.pending_request,
        Some(DecisionRequest::ChooseTargets { .. })
    ) {
        game.submit(Decision::ChooseTargets {
            targets: vec![TargetChoice::Object(bear)],
        })
        .expect("target the bear");
    }
    for _ in 0..20 {
        if !tokens(&game).is_empty() {
            break;
        }
        match game.advance() {
            DecisionRequest::Priority { .. } => {
                game.submit(Decision::PassPriority).expect("pass");
            }
            DecisionRequest::ChooseTargets { .. } => {
                game.submit(Decision::ChooseTargets {
                    targets: vec![TargetChoice::Object(bear)],
                })
                .expect("target the bear");
            }
            other => panic!("unexpected request {other:?}"),
        }
    }
    let made = tokens(&game);
    assert_eq!(made.len(), 1, "the trigger made a copy");
    assert_art(&game, made[0].0, &card_art("test-bear"));
}

#[test]
fn a_copy_of_a_permanent_spell_becomes_a_token_that_shows_the_card_art() {
    let mut game = setup();
    let spell = game.gen_group_id();
    game.stack.push_top(Group::new(
        spell,
        Qty::ONE,
        ObjectState::new_card("test-bear", PlayerId(0)),
    ));
    cast_at(&mut game, "test-fork", spell);
    // The copy is on top of the stack: resolving it makes a token (rule 707.10f).
    assert_eq!(game.stack.runs.len(), 2);
    assert!(game.stack.runs[0].state.is_copy);
    game.resolve_top_of_stack();
    let made = tokens(&game);
    assert_eq!(made.len(), 1, "the copy became a token");
    let token = game.battlefield.find(made[0].0).expect("token");
    let ObjectKind::Token(def) = &token.state.kind else {
        panic!("a token");
    };
    assert_eq!(def.name, "Test Bear");
    assert_eq!(def.power, Some(2));
    assert!(!token.state.is_copy);
    assert_art(&game, made[0].0, &card_art("test-bear"));
    // The original spell is still on the stack and resolves as the card.
    game.resolve_top_of_stack();
    assert!(
        game.battlefield
            .groups
            .iter()
            .any(|g| matches!(&g.state.kind, ObjectKind::Card(id) if id == "test-bear"))
    );
}

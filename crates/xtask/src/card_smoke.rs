//! Headless smoke testing for supported cards.
//!
//! For every card the parser marks supported:
//! 1. Starts a two-seat headless game with plain basic-land decks and the card
//!    (and vanilla creatures for attachments/crew).
//! 2. Puts the card into hand or into play with ample mana.
//! 3. Plays N random legal decisions for both seats.
//! 4. Checks all game invariants after every decision.
//! 5. Catches panics per card and runs cards in parallel across cores.

use mtg_cards::{CardDatabase, SupportStatus, is_ignored_layout};
use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, GameStage, GroupId,
    InvariantError, InvariantsChecker, ObjectState, PlayerId, Qty, Rng, SimpleCatalog,
    generate_legal_decision,
};
use mtg_ir::mana::ManaColor;
use mtg_ir::obj_ref::CounterKind;
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// A failure encountered during smoke testing of a card.
#[derive(Debug, Clone)]
pub enum SmokeFailure {
    Panic {
        step: usize,
        message: String,
    },
    InvariantViolation {
        step: usize,
        decision: String,
        error: InvariantError,
    },
    EffectMismatch {
        step: usize,
        card: String,
        message: String,
    },
    InvalidDecision {
        step: usize,
        decision: String,
        error: String,
    },
    NoLegalDecision {
        step: usize,
        request: String,
    },
    SetupError(String),
}

impl SmokeFailure {
    pub fn kind(&self) -> String {
        match self {
            SmokeFailure::Panic { message, .. } => {
                let first_line = message.lines().next().unwrap_or("panic").trim();
                format!("Panic: {first_line}")
            }
            SmokeFailure::InvariantViolation { error, .. } => match error {
                InvariantError::DuplicateGroupId { .. } => "Invariant: DuplicateGroupId".into(),
                InvariantError::DanglingAttachment { .. } => "Invariant: DanglingAttachment".into(),
                InvariantError::CharacteristicsPanic(_) => "Invariant: CharacteristicsPanic".into(),
                InvariantError::NonCreatureDiedToZeroToughness { .. } => {
                    "Invariant: NonCreatureDiedToZeroToughness".into()
                }
                InvariantError::SoftLock { .. } => "Invariant: SoftLock".into(),
                InvariantError::NoLegalDecision(_) => "Invariant: NoLegalDecision".into(),
                InvariantError::NegativeQuantity { .. } => "Invariant: NegativeQuantity".into(),
                InvariantError::ViewPanic(_) => "Invariant: ViewPanic".into(),
                InvariantError::AttachmentLostInCombat { .. } => {
                    "Invariant: AttachmentLostInCombat".into()
                }
                InvariantError::ArtifactTokenIsCreature { .. } => {
                    "Invariant: ArtifactTokenIsCreature".into()
                }
                InvariantError::EffectMismatch(msg) => {
                    let first_line = msg.lines().next().unwrap_or("EffectMismatch").trim();
                    format!("EffectMismatch: {first_line}")
                }
                InvariantError::EffectScopeLeak(_) => "Invariant: EffectScopeLeak".into(),
                InvariantError::OptionalTriggerNotAsked { .. } => {
                    "Invariant: OptionalTriggerNotAsked".into()
                }
                InvariantError::CommanderDesignation(_) => "Invariant: CommanderDesignation".into(),
                InvariantError::LeftPlayerHoldsObjects(_) => {
                    "Invariant: LeftPlayerHoldsObjects".into()
                }
                InvariantError::ViewDisagreement(msg) => {
                    if msg.contains("summoning sick") {
                        "Invariant: ViewDisagreement (Haste creature shown as summoning sick)"
                            .into()
                    } else {
                        format!("Invariant: ViewDisagreement ({msg})")
                    }
                }
            },
            SmokeFailure::EffectMismatch { message, .. } => {
                let first_line = message.lines().next().unwrap_or("EffectMismatch").trim();
                format!("EffectMismatch: {first_line}")
            }
            SmokeFailure::InvalidDecision { error, .. } => {
                format!("InvalidDecision: {error}")
            }
            SmokeFailure::NoLegalDecision { .. } => "NoLegalDecision".into(),
            SmokeFailure::SetupError(e) => format!("SetupError: {e}"),
        }
    }

    pub fn step(&self) -> usize {
        match self {
            SmokeFailure::Panic { step, .. } => *step,
            SmokeFailure::InvariantViolation { step, .. } => *step,
            SmokeFailure::EffectMismatch { step, .. } => *step,
            SmokeFailure::InvalidDecision { step, .. } => *step,
            SmokeFailure::NoLegalDecision { step, .. } => *step,
            SmokeFailure::SetupError(_) => 0,
        }
    }

    pub fn detail(&self) -> String {
        match self {
            SmokeFailure::Panic { step, message } => {
                format!("Panic at step {step}: {message}")
            }
            SmokeFailure::InvariantViolation {
                step,
                decision,
                error,
            } => {
                format!("Invariant error at step {step} after {decision}: {error}")
            }
            SmokeFailure::EffectMismatch {
                step,
                card,
                message,
            } => {
                format!("Effect mismatch on '{card}' at step {step}: {message}")
            }
            SmokeFailure::InvalidDecision {
                step,
                decision,
                error,
            } => {
                format!("Invalid decision at step {step} for {decision}: {error}")
            }
            SmokeFailure::NoLegalDecision { step, request } => {
                format!("No legal decision at step {step} for request: {request}")
            }
            SmokeFailure::SetupError(e) => {
                format!("Setup error: {e}")
            }
        }
    }
}

fn downcast_panic(panic: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = panic.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = panic.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic payload".to_string()
    }
}

/// Builds the base catalog containing synthetic basic lands and vanilla creatures.
pub fn make_base_catalog() -> SimpleCatalog {
    let mut catalog = SimpleCatalog::new();

    // Register basic land and creature types
    mtg_text::registry::register_type_line("Basic Land - Plains");
    mtg_text::registry::register_type_line("Basic Land - Island");
    mtg_text::registry::register_type_line("Basic Land - Swamp");
    mtg_text::registry::register_type_line("Basic Land - Mountain");
    mtg_text::registry::register_type_line("Basic Land - Forest");
    mtg_text::registry::register_type_line("Creature - Bear");
    mtg_text::registry::register_type_line("Creature - Human Knight");

    let plains_face = mtg_text::parse_card(
        "Plains",
        None,
        "Basic Land - Plains",
        Some("{T}: Add {W}."),
        None,
        None,
        None,
        None,
    )
    .expect("parse Plains");
    catalog.add(CardDef::from_face("plains", plains_face));

    let island_face = mtg_text::parse_card(
        "Island",
        None,
        "Basic Land - Island",
        Some("{T}: Add {U}."),
        None,
        None,
        None,
        None,
    )
    .expect("parse Island");
    catalog.add(CardDef::from_face("island", island_face));

    let swamp_face = mtg_text::parse_card(
        "Swamp",
        None,
        "Basic Land - Swamp",
        Some("{T}: Add {B}."),
        None,
        None,
        None,
        None,
    )
    .expect("parse Swamp");
    catalog.add(CardDef::from_face("swamp", swamp_face));

    let mountain_face = mtg_text::parse_card(
        "Mountain",
        None,
        "Basic Land - Mountain",
        Some("{T}: Add {R}."),
        None,
        None,
        None,
        None,
    )
    .expect("parse Mountain");
    catalog.add(CardDef::from_face("mountain", mountain_face));

    let forest_face = mtg_text::parse_card(
        "Forest",
        None,
        "Basic Land - Forest",
        Some("{T}: Add {G}."),
        None,
        None,
        None,
        None,
    )
    .expect("parse Forest");
    catalog.add(CardDef::from_face("forest", forest_face));

    let bear_face = mtg_text::parse_card(
        "Test Bear",
        Some("{1}{G}"),
        "Creature - Bear",
        None,
        Some("2"),
        Some("2"),
        None,
        None,
    )
    .expect("parse Test Bear");
    catalog.add(CardDef::from_face("test-bear", bear_face));

    let knight_face = mtg_text::parse_card(
        "Test Knight",
        Some("{1}{W}"),
        "Creature - Human Knight",
        None,
        Some("2"),
        Some("2"),
        None,
        None,
    )
    .expect("parse Test Knight");
    catalog.add(CardDef::from_face("test-knight", knight_face));

    catalog
}

fn make_basic_deck() -> Vec<String> {
    let mut deck = Vec::new();
    for _ in 0..4 {
        deck.push("plains".to_string());
        deck.push("island".to_string());
        deck.push("swamp".to_string());
        deck.push("mountain".to_string());
        deck.push("forest".to_string());
    }
    for _ in 0..2 {
        deck.push("test-bear".to_string());
        deck.push("test-knight".to_string());
    }
    deck
}

/// Runs a single card smoke test given a CardDef.
pub fn run_smoke_test_for_card_def(
    card_def: &CardDef,
    seed: u64,
    steps: usize,
) -> Result<(), SmokeFailure> {
    let mut catalog = make_base_catalog();
    catalog.add(card_def.clone());
    let catalog = Arc::new(catalog);

    let deck0 = make_basic_deck();
    let deck1 = make_basic_deck();

    let config = FormatConfig {
        player_count: 2,
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        ..Default::default()
    };

    let game_create_res = catch_unwind(AssertUnwindSafe(|| {
        Game::new(
            config,
            mtg_core::SeatDeck::from_mains(vec![deck0, deck1]),
            seed,
            catalog,
        )
    }));
    let mut game = match game_create_res {
        Ok(Ok(g)) => g,
        Ok(Err(e)) => return Err(SmokeFailure::SetupError(format!("Game::new failed: {e}"))),
        Err(p) => {
            return Err(SmokeFailure::Panic {
                step: 0,
                message: downcast_panic(p),
            });
        }
    };

    // Play through initial mulligans to enter the play phase
    loop {
        let adv_res = catch_unwind(AssertUnwindSafe(|| game.advance()));
        let req = match adv_res {
            Ok(r) => r,
            Err(p) => {
                return Err(SmokeFailure::Panic {
                    step: 0,
                    message: downcast_panic(p),
                });
            }
        };

        match req {
            DecisionRequest::Mulligan { .. } => {
                let sub_res = catch_unwind(AssertUnwindSafe(|| game.submit(Decision::Keep)));
                if let Err(p) = sub_res {
                    return Err(SmokeFailure::Panic {
                        step: 0,
                        message: downcast_panic(p),
                    });
                }
            }
            DecisionRequest::LondonMulliganBottom { cards, count, .. } => {
                let bottom_cards: Vec<GroupId> = cards.into_iter().take(count).collect();
                let sub_res = catch_unwind(AssertUnwindSafe(|| {
                    game.submit(Decision::LondonMulliganBottom {
                        card_ids: bottom_cards,
                    })
                }));
                if let Err(p) = sub_res {
                    return Err(SmokeFailure::Panic {
                        step: 0,
                        message: downcast_panic(p),
                    });
                }
            }
            DecisionRequest::Priority { .. } | DecisionRequest::GameOver(_) => break,
            other => {
                return Err(SmokeFailure::SetupError(format!(
                    "Unexpected request during mulligans: {other:?}"
                )));
            }
        }
    }

    // Populate battlefield with vanilla creatures for attachments, crewing, and combat
    let gid_bear0 = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-bear", PlayerId(0)),
        Qty::ONE,
        false,
        gid_bear0,
    );
    let gid_knight0 = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-knight", PlayerId(0)),
        Qty::ONE,
        false,
        gid_knight0,
    );

    let gid_bear1 = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-bear", PlayerId(1)),
        Qty::ONE,
        false,
        gid_bear1,
    );
    let gid_knight1 = game.gen_group_id();
    game.battlefield.insert(
        ObjectState::new_card("test-knight", PlayerId(1)),
        Qty::ONE,
        false,
        gid_knight1,
    );

    // Provide lands and ample mana for both seats
    for color in [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
        ManaColor::Colorless,
    ] {
        game.players[0].mana_pool.add(color, &Qty::from(30));
        game.players[1].mana_pool.add(color, &Qty::from(30));
    }

    for (land_id, seat) in [
        ("plains", 0),
        ("island", 0),
        ("swamp", 0),
        ("mountain", 0),
        ("forest", 0),
        ("plains", 1),
        ("island", 1),
        ("swamp", 1),
        ("mountain", 1),
        ("forest", 1),
    ] {
        let gid = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card(land_id, PlayerId(seat)),
            Qty::ONE,
            false,
            gid,
        );
    }

    // Put the test card into Seat 0's hand
    let card_gid = game.gen_group_id();
    game.players[0].hand.insert(
        ObjectState::new_card(&card_def.card_id, PlayerId(0)),
        Qty::ONE,
        false,
        card_gid,
    );

    // If it is a permanent and not legendary, also put a copy directly onto the battlefield
    let is_instant_or_sorcery = card_def.faces.iter().any(|f| {
        f.card_types.contains(&CardType::Instant) || f.card_types.contains(&CardType::Sorcery)
    });
    let is_legendary = card_def.faces.iter().any(|f| {
        f.supertypes
            .contains(&mtg_ir::card_type::SuperType::Legendary)
    });

    if !is_instant_or_sorcery && !is_legendary {
        let bf_gid = game.gen_group_id();
        let mut state = ObjectState::new_card(&card_def.card_id, PlayerId(0));
        if let Some(l) = card_def.face.loyalty {
            state
                .counters
                .insert(CounterKind::Loyalty, Qty::from(l as i64));
        }
        if let Some(d) = card_def.face.defense {
            state
                .counters
                .insert(CounterKind::Defense, Qty::from(d as i64));
        }
        game.battlefield.insert(state, Qty::ONE, false, bf_gid);
    }

    // The first priority request is older than the board that was just laid out. Ask again, so
    // that the board settles before the checker watches it: an Aura that is attached to nothing
    // goes to the graveyard here, and its trigger goes on the stack.
    game.pending_request = None;
    if let Err(p) = catch_unwind(AssertUnwindSafe(|| game.advance())) {
        return Err(SmokeFailure::Panic {
            step: 0,
            message: downcast_panic(p),
        });
    }

    // Initialize invariants checker
    let mut checker = InvariantsChecker::new();
    checker.seed_battlefield(&game);

    if let Err(e) = checker.check_after_decision(&game, None) {
        if let InvariantError::EffectMismatch(msg) = e {
            return Err(SmokeFailure::EffectMismatch {
                step: 0,
                card: card_def.name.clone(),
                message: msg,
            });
        }
        return Err(SmokeFailure::InvariantViolation {
            step: 0,
            decision: "initial_setup".to_string(),
            error: e,
        });
    }

    let mut rng = Rng::seed_from_u64(seed);

    // Run decision loop for up to `steps` steps
    for step_idx in 0..steps {
        let adv_res = catch_unwind(AssertUnwindSafe(|| game.advance()));
        let req = match adv_res {
            Ok(r) => r,
            Err(p) => {
                return Err(SmokeFailure::Panic {
                    step: step_idx,
                    message: downcast_panic(p),
                });
            }
        };

        if matches!(req, DecisionRequest::GameOver(_)) || matches!(game.stage, GameStage::Over(_)) {
            break;
        }

        let mut decision = match generate_legal_decision(&game, &mut rng) {
            Some(d) => d,
            None => {
                return Err(SmokeFailure::NoLegalDecision {
                    step: step_idx,
                    request: format!("{req:?}"),
                });
            }
        };

        // SMOKE_TRACE prints each question and the answer chosen, to replay a failure by eye.
        if std::env::var("SMOKE_TRACE").is_ok() {
            let mut asked = format!("{req:?}");
            asked.truncate(240);
            let stack: Vec<String> = game
                .stack
                .runs
                .iter()
                .map(|r| format!("{}:{:?}", r.id.0, r.state.targets))
                .collect();
            eprintln!(
                "#{step_idx} {:?} active {} stack {stack:?}\n  {asked}\n    -> {decision:?}",
                game.step, game.active_player
            );
        }

        // Random attack and block declarations are often illegal (flying, menace, ...) and the
        // generator does not model that, so those retry a few times and then declare nothing.
        // Every other rejected decision is a finding: the engine offered an illegal answer.
        let is_declaration = matches!(
            decision,
            Decision::DeclareAttackers { .. } | Decision::DeclareBlockers { .. }
        );
        let mut attempts = 0;
        loop {
            let decision_clone = decision.clone();
            let sub_res = catch_unwind(AssertUnwindSafe(|| game.submit(decision_clone)));
            match sub_res {
                Ok(Ok(())) => break,
                Ok(Err(e)) => {
                    if !is_declaration {
                        if std::env::var("SMOKE_DEBUG").is_ok() {
                            eprintln!(
                                "REQ {:?}
BF {:?}",
                                req, game.battlefield.groups
                            );
                        }
                        return Err(SmokeFailure::InvalidDecision {
                            step: step_idx,
                            decision: format!("{decision:?}"),
                            error: e.to_string(),
                        });
                    }
                    attempts += 1;
                    if attempts > 10 {
                        return Err(SmokeFailure::InvalidDecision {
                            step: step_idx,
                            decision: format!("{decision:?}"),
                            error: e.to_string(),
                        });
                    }
                    decision = if attempts == 10 {
                        match decision {
                            Decision::DeclareAttackers { .. } => {
                                Decision::DeclareAttackers { attacks: vec![] }
                            }
                            _ => Decision::DeclareBlockers { blocks: vec![] },
                        }
                    } else {
                        match generate_legal_decision(&game, &mut rng) {
                            Some(d) => d,
                            None => decision,
                        }
                    };
                }
                Err(p) => {
                    return Err(SmokeFailure::Panic {
                        step: step_idx,
                        message: downcast_panic(p),
                    });
                }
            }
        }

        // Advance after submitting to process triggers, SBAs, and generate the next request
        let post_adv = catch_unwind(AssertUnwindSafe(|| game.advance()));
        if let Err(p) = post_adv {
            return Err(SmokeFailure::Panic {
                step: step_idx,
                message: downcast_panic(p),
            });
        }

        if let Err(e) = checker.check_after_decision(&game, Some(&decision)) {
            if std::env::var("SMOKE_DEBUG").is_ok() {
                eprintln!(
                    "LOG
{}",
                    game.full_log().join(
                        "
"
                    )
                );
                eprintln!("PENDING {:?}", game.pending_request);
                eprintln!("PCAST {:?}", game.pending_cast);
                for g in &game.battlefield.groups {
                    eprintln!(
                        "BFG {:?} {:?} att={:?}",
                        g.id, g.state.kind, g.state.attached_to
                    );
                }
            }
            if let InvariantError::EffectMismatch(msg) = e {
                return Err(SmokeFailure::EffectMismatch {
                    step: step_idx,
                    card: card_def.name.clone(),
                    message: msg,
                });
            }
            return Err(SmokeFailure::InvariantViolation {
                step: step_idx,
                decision: format!("{decision:?}"),
                error: e,
            });
        }
    }

    Ok(())
}

/// Seed for one card: stable across runs so `--card NAME --seed S` reproduces a failure.
fn card_seed(base: u64, name: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    base ^ h
}

/// Runs card smoke testing over cards in the card database.
pub fn run_card_smoke(
    repo_root: &Path,
    db_path: Option<&Path>,
    limit: Option<usize>,
    card_name: Option<&str>,
    seed: u64,
    steps: usize,
) -> anyhow::Result<()> {
    let resolved_db = match db_path {
        Some(p) => p.to_path_buf(),
        None => repo_root.join(".cache/cards.sqlite"),
    };

    if !resolved_db.exists() {
        return Err(anyhow::anyhow!(
            "Card database not found at {}",
            resolved_db.display()
        ));
    }

    println!("Opening database at {}", resolved_db.display());
    let db = CardDatabase::open(&resolved_db)?;

    // Register type lines from distinct cards
    {
        let conn =
            Connection::open_with_flags(&resolved_db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut stmt = conn.prepare("SELECT DISTINCT type_line FROM cards")?;
        for tl in stmt.query_map([], |r| r.get::<_, String>(0))?.flatten() {
            mtg_text::registry::register_type_line(&tl);
        }
    }

    // Collect candidate cards to test
    let mut candidate_cards: Vec<(String, String)> = Vec::new(); // (oracle_id, name)
    {
        let conn =
            Connection::open_with_flags(&resolved_db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        if let Some(target) = card_name {
            let mut stmt = conn.prepare(
                "SELECT oracle_id, name, layout FROM cards WHERE name = ?1 COLLATE NOCASE",
            )?;
            let rows = stmt.query_map([target], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            for r in rows {
                let (oid, name, layout) = r?;
                if !is_ignored_layout(&layout) {
                    candidate_cards.push((oid, name));
                }
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT oracle_id, name, layout FROM cards WHERE type_line NOT IN ('Card // Card', 'Card', 'Stickers')",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            for r in rows {
                let (oid, name, layout) = r?;
                if !is_ignored_layout(&layout) {
                    candidate_cards.push((oid, name));
                }
            }
        }
    }

    println!(
        "Found {} candidate cards in database.",
        candidate_cards.len()
    );

    // Filter to cards the parser marks supported
    let mut supported_cards: Vec<CardDef> = Vec::new();
    for (oid, name) in candidate_cards {
        match db.get_or_parse_card_def(&oid) {
            Ok((card_def, status)) => {
                if matches!(status, SupportStatus::Implemented) {
                    supported_cards.push(card_def);
                }
            }
            Err(e) => {
                if card_name.is_some() {
                    eprintln!("Card {name} error: {e}");
                }
            }
        }
    }

    println!(
        "Supported cards: {} (parser implemented)",
        supported_cards.len()
    );

    if let Some(n) = limit {
        supported_cards.truncate(n);
        println!("Limiting run to {} cards.", supported_cards.len());
    }

    if supported_cards.is_empty() {
        println!("No supported cards to test.");
        return Ok(());
    }

    let total_cards = supported_cards.len();
    let num_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    println!("Running smoke tests across {num_threads} threads (seed: {seed}, steps: {steps})...");

    let next_index = AtomicUsize::new(0);
    let cards_ref = Arc::new(supported_cards);
    let results: Mutex<Vec<(String, Result<(), SmokeFailure>)>> = Mutex::new(Vec::new());

    std::thread::scope(|s| {
        for _ in 0..num_threads {
            s.spawn(|| {
                loop {
                    let idx = next_index.fetch_add(1, Ordering::Relaxed);
                    if idx >= cards_ref.len() {
                        break;
                    }
                    let card = &cards_ref[idx];
                    let card_seed = card_seed(seed, &card.name);
                    let res = run_smoke_test_for_card_def(card, card_seed, steps);
                    let mut lock = results.lock().unwrap();
                    lock.push((card.name.clone(), res));
                }
            });
        }
    });

    let final_results = results.into_inner().unwrap();
    let mut passed_count = 0;
    let mut failure_groups: BTreeMap<String, Vec<(String, usize, String)>> = BTreeMap::new(); // kind -> [(card_name, step, detail)]

    for (name, res) in final_results {
        match res {
            Ok(()) => passed_count += 1,
            Err(fail) => {
                let kind = fail.kind();
                let step = fail.step();
                let detail = fail.detail();
                failure_groups
                    .entry(kind)
                    .or_default()
                    .push((name, step, detail));
            }
        }
    }

    println!("\n=== Card Smoke Test Summary ===");
    println!("Total evaluated: {total_cards}");
    println!("Passed:          {passed_count}");
    println!(
        "Failed:          {}",
        total_cards.saturating_sub(passed_count)
    );

    if !failure_groups.is_empty() {
        println!("\nFailures grouped by failure kind:");
        for (kind, cards) in &failure_groups {
            println!("\n[{}] - {} cards", kind, cards.len());
            let examples: Vec<&str> = cards.iter().take(5).map(|(n, _, _)| n.as_str()).collect();
            println!("  Examples: {}", examples.join(", "));
            if let Some((first_name, first_step, first_detail)) = cards.first() {
                println!("  Sample failure detail: {first_detail}");
                println!(
                    "  Repro: cargo xtask card-smoke --card \"{}\" --seed {} --steps {}",
                    first_name,
                    seed,
                    steps.max(*first_step + 1)
                );
            }
        }
        std::process::exit(1);
    }

    println!("All supported cards passed smoke tests without invariant violations or panics!");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_smoke_harness_on_invented_cards() {
        // Test 1: Vanilla creature
        let bear_face = mtg_text::parse_card(
            "Test Forest Bear",
            Some("{1}{G}"),
            "Creature - Bear",
            None,
            Some("2"),
            Some("2"),
            None,
            None,
        )
        .expect("parse Test Forest Bear");
        let bear_def = CardDef::from_face("test-forest-bear", bear_face);
        let res = run_smoke_test_for_card_def(&bear_def, 42, 20);
        assert!(res.is_ok(), "Test Forest Bear failed: {res:?}");

        // Test 2: Equipment
        mtg_text::registry::register_type_line("Artifact - Equipment");
        let equip_face = mtg_text::parse_card(
            "Test Wooden Sword",
            Some("{1}"),
            "Artifact - Equipment",
            Some("Equipped creature gets +1/+0.\nEquip {1}"),
            None,
            None,
            None,
            None,
        )
        .expect("parse Test Wooden Sword");
        let equip_def = CardDef::from_face("test-wooden-sword", equip_face);
        let res = run_smoke_test_for_card_def(&equip_def, 43, 20);
        assert!(res.is_ok(), "Test Wooden Sword failed: {res:?}");

        // Test 3: Aura
        mtg_text::registry::register_type_line("Enchantment - Aura");
        let aura_face = mtg_text::parse_card(
            "Test Holy Shield",
            Some("{W}"),
            "Enchantment - Aura",
            Some("Enchant creature\nEnchanted creature gets +0/+2."),
            None,
            None,
            None,
            None,
        )
        .expect("parse Test Holy Shield");
        let aura_def = CardDef::from_face("test-holy-shield", aura_face);
        let res = run_smoke_test_for_card_def(&aura_def, 44, 20);
        assert!(res.is_ok(), "Test Holy Shield failed: {res:?}");

        // Test 4: Instant spell
        let instant_face = mtg_text::parse_card(
            "Test Giant Pump",
            Some("{G}"),
            "Instant",
            Some("Target creature gets +5/+1 until end of turn."),
            None,
            None,
            None,
            None,
        )
        .expect("parse Test Giant Pump");
        let instant_def = CardDef::from_face("test-giant-pump", instant_face);
        let res = run_smoke_test_for_card_def(&instant_def, 45, 20);
        assert!(res.is_ok(), "Test Giant Pump failed: {res:?}");

        // Test 5: Keyword creature
        mtg_text::registry::register_type_line("Creature - Griffin");
        let griffin_face = mtg_text::parse_card(
            "Test Sky Griffin",
            Some("{2}{W}"),
            "Creature - Griffin",
            Some("Flying, vigilance"),
            Some("2"),
            Some("2"),
            None,
            None,
        )
        .expect("parse Test Sky Griffin");
        let griffin_def = CardDef::from_face("test-sky-griffin", griffin_face);
        let res = run_smoke_test_for_card_def(&griffin_def, 46, 20);
        assert!(res.is_ok(), "Test Sky Griffin failed: {res:?}");
    }
}

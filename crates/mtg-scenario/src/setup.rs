//! Turns a scenario or a rules test into a game: the card definitions, the options and the
//! commanders it asks for. Both runners build their games here.

use crate::deck_check::check_format_deck;
use crate::parser::{CardDefLine, ScenarioAttackTarget, ScenarioCmd};
use crate::runner::execute_step;
use anyhow::{Result, anyhow};
use mtg_core::{
    CardCatalog, CardDef, FormatConfig, FreeMulligan, Game, GameStage, Qty, SimpleCatalog,
};
use mtg_ir::mana::Color;
use std::collections::HashMap;
use std::sync::Arc;

/// One scenario or rules test: its card definitions and its steps in order.
pub(crate) struct Script<'a> {
    pub cards: Vec<&'a CardDefLine>,
    pub multifaces: Vec<&'a ScenarioCmd>,
    /// The pairs of cards whose names are interchangeable (rule 201.3).
    pub interchangeable: Vec<(&'a str, &'a str)>,
    pub steps: Vec<&'a ScenarioCmd>,
}

impl Script<'_> {
    /// The game the steps run in, with `extra_cards` built elsewhere besides the script's own.
    pub fn build_game(&self, extra_cards: Vec<(String, CardDef)>) -> Result<Game> {
        build_game(
            self.cards.iter().copied(),
            self.multifaces.iter().copied(),
            &self.interchangeable,
            self.steps.iter().copied(),
            extra_cards,
        )
    }

    /// Runs the step at `idx`. A deck check reads the steps up to it instead of the game.
    pub fn run_step(&self, game: &mut Game, idx: usize) -> Result<()> {
        match self.steps[idx] {
            ScenarioCmd::ExpectFormatDeck {
                seat,
                format,
                legal,
            } => check_format_deck(
                &self.cards,
                &self.multifaces,
                &self.steps[..=idx],
                *seat,
                format,
                *legal,
            ),
            cmd => execute_step(game, cmd),
        }
    }
}

/// Every resolution is checked against what its effects promise (rule 608.2).
pub(crate) fn check_effects(game: &Game) -> Result<()> {
    match game.effect_mismatches.first() {
        Some(mismatch) => Err(anyhow!("Effect mismatch: {mismatch}")),
        None => Ok(()),
    }
}

/// A color named by its word or its letter.
fn parse_color(word: &str) -> Option<Color> {
    match word.to_ascii_lowercase().as_str() {
        "white" | "w" => Some(Color::White),
        "blue" | "u" => Some(Color::Blue),
        "black" | "b" => Some(Color::Black),
        "red" | "r" => Some(Color::Red),
        "green" | "g" => Some(Color::Green),
        _ => None,
    }
}

/// The colors each card's `color_indicator` options give it (rule 204).
pub(crate) fn color_indicators<'a>(
    steps: impl Iterator<Item = &'a ScenarioCmd>,
) -> HashMap<String, Vec<Color>> {
    let mut indicators: HashMap<String, Vec<Color>> = HashMap::new();
    for cmd in steps {
        if let ScenarioCmd::Option { name, value } = cmd
            && name == "color_indicator"
            && let Some((card_name, words)) = value.split_once('=')
        {
            for color in words
                .split(|c: char| !c.is_alphabetic())
                .filter_map(parse_color)
            {
                let colors = indicators
                    .entry(card_name.trim().trim_matches('"').to_string())
                    .or_default();
                if !colors.contains(&color) {
                    colors.push(color);
                }
            }
        }
    }
    indicators
}

/// Builds a `Game` in `GameStage::Play` from card definitions, multiface definitions,
/// step/option commands, and optional extra pre-built cards.
fn build_game<'a>(
    cards: impl Iterator<Item = &'a CardDefLine>,
    multifaces: impl Iterator<Item = &'a ScenarioCmd>,
    interchangeable: &[(&str, &str)],
    steps: impl Iterator<Item = &'a ScenarioCmd> + Clone,
    extra_cards: Vec<(String, CardDef)>,
) -> Result<Game> {
    let mut catalog = SimpleCatalog::new();
    for (_name, def) in extra_cards {
        catalog.add(def);
    }
    let mut faces_by_name: HashMap<String, mtg_ir::CardFace> = HashMap::new();
    let shared_names =
        mtg_ir::interchangeable::build_canonical_map(interchangeable.iter().copied());
    let share_name = |catalog: &mut SimpleCatalog, name: &str, card_id: &str| {
        if let Some(key) = shared_names.get(&name.trim().to_lowercase()) {
            catalog.set_interchangeable_key(card_id, key.clone());
        }
    };

    let color_indicators = color_indicators(steps.clone());

    // A card can name a subtype that only a later card of the file has, so the parser learns all
    // subtypes first. Otherwise a file could depend on the files that ran before it.
    let cards: Vec<&CardDefLine> = cards.collect();
    for c in &cards {
        mtg_text::registry::register_type_line(&c.type_line);
    }

    for c in cards {
        let card_id = c.name.to_lowercase().replace(' ', "-");
        let oracle = c.oracle_text.as_deref().map(|t| t.replace("\\n", "\n"));
        let mut face = mtg_text::parse_card(
            &c.name,
            c.mana_cost.as_deref(),
            &c.type_line,
            oracle.as_deref(),
            c.power.as_deref(),
            c.toughness.as_deref(),
            c.loyalty.as_deref(),
            c.defense.as_deref(),
        )
        .map_err(|e| anyhow!("Failed to parse card '{}': {e}", c.name))?;

        if let Some(cols) = color_indicators.get(&c.name) {
            face.abilities.push(mtg_ir::ability::Ability::Static(
                mtg_ir::ability::StaticAbility {
                    filter: mtg_ir::filter::Filter::SelfRef,
                    modifications: vec![mtg_ir::continuous::ContinuousModification::SetColors(
                        cols.clone(),
                    )],
                    condition: None,
                    replacement: None,
                },
            ));
        }

        faces_by_name.insert(c.name.clone(), face.clone());
        catalog.add(CardDef::from_face(card_id.clone(), face));
        share_name(&mut catalog, &c.name, &card_id);
    }

    for mf in multifaces {
        if let ScenarioCmd::MultiFace {
            layout,
            name,
            faces,
        } = mf
        {
            let card_id = name.to_lowercase().replace(' ', "-");
            let layout = mtg_ir::CardLayout::from_scryfall_layout(layout);
            let parts = faces
                .iter()
                .map(|f| {
                    faces_by_name
                        .get(f)
                        .cloned()
                        .or_else(|| {
                            let f_id = f.to_lowercase().replace(' ', "-");
                            catalog.get(&f_id).map(|d| d.face.clone())
                        })
                        .ok_or_else(|| anyhow!("Face '{f}' of '{name}' is not defined"))
                })
                .collect::<Result<Vec<_>>>()?;
            let mut def = CardDef::with_faces(card_id.clone(), layout, parts);
            def.name = name.clone();
            catalog.add(def);
            share_name(&mut catalog, name, &card_id);
        }
    }

    let mut max_seat = 2usize;
    let mut format_key: Option<mtg_cards::FormatKey> = None;
    let mut attack_multiple_players: Option<bool> = None;
    let mut free_mulligan: Option<FreeMulligan> = None;
    let mut starting_hand_size: Option<usize> = None;
    let mut deck_of: Option<String> = None;
    let mut random_seating: Option<bool> = None;
    let mut seed = 42u64;
    let mut starting_life: Option<i64> = None;
    let mut commander_damage_opt: Option<i64> = None;
    let mut commander_tax_opt: Option<i64> = None;
    let mut brawl_opt = false;
    let mut scripted_rolls: Vec<u32> = Vec::new();

    for cmd in steps.clone() {
        match cmd {
            ScenarioCmd::SetLife { seat, .. }
            | ScenarioCmd::SetMana { seat, .. }
            | ScenarioCmd::ZoneSetup { seat, .. }
            | ScenarioCmd::TurnSetup { seat, .. }
            | ScenarioCmd::Activate { seat, .. }
            | ScenarioCmd::SpecialAction { seat, .. }
            | ScenarioCmd::ExpectLife { seat, .. }
            | ScenarioCmd::ExpectCannotCast { seat, .. }
            | ScenarioCmd::ExpectPiles { seat, .. }
            | ScenarioCmd::ExpectPowerToughness { seat, .. }
            | ScenarioCmd::ExpectSummoningSick { seat, .. }
            | ScenarioCmd::StartOfTurn { seat }
            | ScenarioCmd::ExpectMana { seat, .. }
            | ScenarioCmd::ExpectZone { seat, .. }
            | ScenarioCmd::ExpectTopCard { seat, .. }
            | ScenarioCmd::ExpectZoneEmpty { seat, .. }
            | ScenarioCmd::ExpectAttractionDeck { seat, .. }
            | ScenarioCmd::Concede { seat }
            | ScenarioCmd::ExpectPlayerLost { seat }
            | ScenarioCmd::ExpectDungeon { seat, .. }
            | ScenarioCmd::ExpectDungeonsCompleted { seat, .. }
            | ScenarioCmd::ExpectActivation { seat, .. }
            | ScenarioCmd::ExpectCanCast { seat, .. }
            | ScenarioCmd::ExpectCannotBlock { seat, .. }
            | ScenarioCmd::ExpectDecisionKind { seat, .. }
            | ScenarioCmd::ExpectDecider { seat, .. }
            | ScenarioCmd::As { seat, .. } => {
                if *seat > max_seat {
                    max_seat = *seat;
                }
            }
            ScenarioCmd::ExpectCardTapped {
                seat: Some(seat), ..
            }
            | ScenarioCmd::ExpectCardColor {
                seat: Some(seat), ..
            }
            | ScenarioCmd::ExpectCounters {
                seat: Some(seat), ..
            }
            | ScenarioCmd::ExpectDamage {
                seat: Some(seat), ..
            } => {
                if *seat > max_seat {
                    max_seat = *seat;
                }
            }
            ScenarioCmd::Game(step) => {
                if let Some(seat) = step.seat() {
                    max_seat = max_seat.max(seat);
                }
            }
            ScenarioCmd::AttackTargets { attacks, .. } => {
                for (_, _, target) in attacks {
                    if let ScenarioAttackTarget::Seat(s) = target
                        && *s > max_seat
                    {
                        max_seat = *s;
                    }
                }
            }
            ScenarioCmd::Option { name, value } => {
                match name.as_str() {
                    "format" => {
                        format_key = mtg_cards::FormatKey::from_str_key(value);
                        if format_key.is_none() {
                            return Err(anyhow!("Unknown format option: {value}"));
                        }
                    }
                    "attack_multiple_players" => {
                        attack_multiple_players = Some(value.parse::<bool>()?);
                    }
                    "random_seating" => {
                        random_seating = Some(value.parse::<bool>()?);
                    }
                    "deck_of" => {
                        deck_of = Some(value.trim().to_lowercase().replace(' ', "-"));
                    }
                    "starting_hand_size" => {
                        starting_hand_size = Some(value.parse::<usize>()?);
                    }
                    "free_mulligan" => {
                        free_mulligan = Some(match value.to_lowercase().as_str() {
                            "never" => FreeMulligan::Never,
                            "multiplayer" => FreeMulligan::Multiplayer,
                            "always" => FreeMulligan::Always,
                            _ => return Err(anyhow!("Unknown free_mulligan option: {value}")),
                        });
                    }
                    "starting_life" => {
                        starting_life = Some(value.parse::<i64>()?);
                    }
                    "commander_damage" => {
                        commander_damage_opt = Some(value.parse::<i64>()?);
                    }
                    "commander_tax" => {
                        commander_tax_opt = Some(value.parse::<i64>()?);
                    }
                    "brawl" => {
                        brawl_opt = true;
                    }
                    "seed" => {
                        seed = value.parse::<u64>()?;
                    }
                    "scripted_rolls" => {
                        scripted_rolls = value
                            .split(',')
                            .map(|v| v.trim().parse::<u32>())
                            .collect::<Result<Vec<_>, _>>()?;
                    }
                    // Read while the cards load or by the deck check.
                    "color_indicator" | "commander_color" | "not_legal_in" => {}
                    _ => return Err(anyhow!("Unknown option: {name}")),
                }
            }
            _ => {}
        }
    }

    let (commander_rules, mut seat_decks) = commander_setup(steps, max_seat)?;
    if let Some(card) = &deck_of {
        for deck in &mut seat_decks {
            deck.main = vec![card.clone(); 40];
        }
    }
    let mut config = if let Some(fk) = format_key {
        let mut cfg = fk.format(max_seat).game;
        if let Some(ref mut cfg_cmd) = cfg.commander {
            if let Some(d) = commander_damage_opt {
                cfg_cmd.damage_to_lose = Some(Qty::from(d));
            }
            if let Some(t) = commander_tax_opt {
                cfg_cmd.tax_per_cast = Qty::from(t);
            }
            if brawl_opt {
                cfg_cmd.damage_to_lose = None;
            }
        } else if let Some(cmd) = commander_rules {
            cfg.commander = Some(cmd);
        }
        cfg
    } else {
        FormatConfig {
            player_count: max_seat,
            starting_life: Qty::from(20),
            starting_hand_size: 0,
            commander: commander_rules,
            ..FormatConfig::default()
        }
    };
    if let Some(v) = attack_multiple_players {
        config.attack_multiple_players = v;
    }
    if let Some(v) = free_mulligan {
        config.free_mulligan = v;
    }
    if let Some(v) = random_seating {
        config.random_seating = v;
    }
    if let Some(v) = starting_hand_size {
        config.starting_hand_size = v;
    }
    if let Some(v) = starting_life {
        config.starting_life = Qty::from(v);
    }

    let mut game = Game::new(config, seat_decks, seed, Arc::new(catalog))
        .map_err(|e| anyhow!("Failed to create game: {e}"))?;

    game.rng.script_rolls(scripted_rolls);

    // Start directly in the Play stage with empty hands and libraries. "option deck_of" keeps what
    // the format deals instead, and "the opening hands of 7 cards are dealt" goes back to the
    // opening hand choice with the libraries of the scenario.
    if deck_of.is_none() {
        for p in &mut game.players {
            p.library.runs.clear();
            p.hand.groups.clear();
        }
        game.stage = GameStage::Play;
    }
    Ok(game)
}

/// The Commander rules and the commanders of each seat that a scenario asks for, as
/// `given seat 1 commander: Name` and the `commander_damage`, `commander_tax` and `brawl`
/// options. Commanders start in the command zone (rule 903.6).
fn commander_setup<'a>(
    cmds: impl Iterator<Item = &'a ScenarioCmd>,
    seats: usize,
) -> Result<(Option<mtg_core::CommanderRules>, Vec<mtg_core::SeatDeck>)> {
    let mut decks = vec![mtg_core::SeatDeck::default(); seats];
    let mut rules: Option<mtg_core::CommanderRules> = None;
    for cmd in cmds {
        match cmd {
            ScenarioCmd::ZoneSetup { seat, zone, items } if zone == "commander" => {
                rules.get_or_insert_with(mtg_core::CommanderRules::default);
                for item in items {
                    decks[seat - 1]
                        .commanders
                        .push(item.name.to_lowercase().replace(' ', "-"));
                }
            }
            ScenarioCmd::ZoneSetup { seat, zone, items } if zone == "companion" => {
                if let Some(first) = items.first() {
                    decks[seat - 1].companion = Some(first.name.to_lowercase().replace(' ', "-"));
                }
            }
            ScenarioCmd::Option { name, value } => match name.as_str() {
                "commander_damage" => {
                    rules
                        .get_or_insert_with(mtg_core::CommanderRules::default)
                        .damage_to_lose = Some(Qty::from(value.parse::<i64>()?));
                }
                "commander_tax" => {
                    rules
                        .get_or_insert_with(mtg_core::CommanderRules::default)
                        .tax_per_cast = Qty::from(value.parse::<i64>()?);
                }
                "brawl" => {
                    rules
                        .get_or_insert_with(mtg_core::CommanderRules::default)
                        .damage_to_lose = None;
                }
                "commander_color" => {
                    if let Some((s_str, col_str)) = value.split_once('=')
                        && let Ok(seat) = s_str.trim().parse::<usize>()
                        && let Some(idx) = seat.checked_sub(1)
                        && idx < decks.len()
                    {
                        let word = col_str.trim().to_ascii_lowercase();
                        let col = parse_color(&word)
                            .ok_or_else(|| anyhow!("Unknown commander color '{word}'"))?;
                        decks[idx].commander_colors.push(Some(col));
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    Ok((rules, decks))
}

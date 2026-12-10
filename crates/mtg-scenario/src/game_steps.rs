//! Steps about the game as a whole: opening hands and mulligans (rule 103), players' counters
//! (rule 122.1) and whether the game is over (rule 104).

use crate::rules::StepKind;
use crate::runner::find_card_in_hand;
use anyhow::{Result, anyhow};
use mtg_core::{Decision, DecisionRequest, Game, GameStage};
use mtg_ir::obj_ref::CounterKind;
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameStep {
    /// Every library is dealt into opening hands of this size and the mulligan stage starts.
    OpeningHands(usize),
    /// The seat takes the first turn.
    StartingPlayer(usize),
    /// The game uses a named format, which sets the starting life total.
    Format(String),
    Keep(usize),
    Mulligan(usize),
    Bottom(usize, Vec<String>),
    ExileAndDraw(usize, String),
    OpeningHandCard(usize, String),
    OpeningHandDone(usize),
    SetCounters(usize, CounterKind, i64),
    ExpectCounters(usize, CounterKind, i64),
    ExpectZoneSize(usize, String, usize),
    ExpectNotOver,
    ExpectTurn(u32, usize),
    ExpectAsked(usize, String),
    ExpectRevealedOpening(usize, String),
    ExpectNoRevealedOpening(usize),
    ExpectRefusedRevealOpening(usize, String),
    /// The player picks the sticker with this number (rule 123.3).
    StickerChoose(usize, u32),
    /// The player puts the chosen sticker on the permanent with this name.
    StickerTarget(usize, String),
    /// The player puts the word of a name sticker after this many words of the name.
    StickerPosition(usize, usize),
    /// A permanent of the seat has this name now (rule 123.6).
    ExpectNamed(usize, String),
    ExpectGraveyardNamed(usize, String),
    ExpectKeyword(usize, String, String, bool),
    /// The named object of the seat, in any public zone, has this many stickers (rule 123.4).
    ExpectStickers(usize, String, usize),
    /// The stickers on the cards of a name in a seat's graveyard, or among its exiled cards.
    ExpectCardStickers {
        seat: usize,
        exile: bool,
        name: String,
        count: usize,
    },
}

impl GameStep {
    /// The seat the step names, so that the game has enough seats.
    pub fn seat(&self) -> Option<usize> {
        match self {
            Self::StartingPlayer(s)
            | Self::Keep(s)
            | Self::Mulligan(s)
            | Self::Bottom(s, _)
            | Self::ExileAndDraw(s, _)
            | Self::OpeningHandCard(s, _)
            | Self::OpeningHandDone(s)
            | Self::SetCounters(s, ..)
            | Self::ExpectCounters(s, ..)
            | Self::ExpectZoneSize(s, ..)
            | Self::ExpectTurn(_, s)
            | Self::ExpectAsked(s, _)
            | Self::ExpectRevealedOpening(s, _)
            | Self::ExpectNoRevealedOpening(s)
            | Self::StickerChoose(s, _)
            | Self::StickerTarget(s, _)
            | Self::StickerPosition(s, _)
            | Self::ExpectNamed(s, _)
            | Self::ExpectGraveyardNamed(s, _)
            | Self::ExpectKeyword(s, ..)
            | Self::ExpectStickers(s, ..)
            | Self::ExpectCardStickers { seat: s, .. }
            | Self::ExpectRefusedRevealOpening(s, _) => Some(*s),
            _ => None,
        }
    }
}

static RE_OPENING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^the opening hands of (\d+) cards? are dealt$").unwrap());
static RE_FORMAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^the format is (\w+)$").unwrap());
static RE_STARTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^seat (\d+) is the starting player$").unwrap());
static RE_KEEP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^seat (\d+) keeps the hand$").unwrap());
static RE_MULL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^seat (\d+) takes a mulligan$").unwrap());
static RE_BOTTOM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^seat (\d+) puts (.+) on the bottom$").unwrap());
static RE_EXILE_DRAW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^seat (\d+) exiles hand and draws with (.+)$").unwrap());
static RE_OPENING_PUT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^seat (\d+) puts (.+) onto the battlefield from opening hand$").unwrap()
});
static RE_OPENING_REVEAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^seat (\d+) reveals (.+) from opening hand$").unwrap());
static RE_OPENING_DONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^seat (\d+) finishes opening hand actions$").unwrap());
static RE_REVEALED_OPENING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^seat (\d+) has (.+) revealed (?:in opening hand|on the table)$").unwrap()
});
static RE_NO_REVEALED_OPENING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^seat (\d+) has no revealed opening hand cards$").unwrap());
static RE_REFUSED_REVEAL_OPENING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^seat (\d+) is refused revealing (.+) from opening hand$").unwrap()
});
static RE_SET_COUNTERS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^seat (\d+) (poison|energy|experience|ticket) counters: (\d+)$").unwrap()
});
static RE_COUNTERS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^seat (\d+) has (\d+) (poison|energy|experience|ticket) counters?$").unwrap()
});
static RE_SIZE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^seat (\d+) has (\d+) cards? in (hand|library|graveyard)$").unwrap()
});
static RE_TURN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^it is turn (\d+) and seat (\d+) is the active player$").unwrap()
});
static RE_ASKED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^seat (\d+) is asked to (keep or mulligan|put \d+ cards? on the bottom|take opening hand actions|reveal the drawn card|choose a sticker|choose the permanent for the sticker|choose where the sticker word goes)$",
    )
    .unwrap()
});
static RE_STICKER_CHOOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^seat (\d+) chooses sticker (\d+)$").unwrap());
static RE_STICKER_TARGET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat (\d+) puts the sticker on "?([^"]+?)"?$"#).unwrap());
static RE_STICKER_POSITION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^seat (\d+) puts the sticker after word (\d+)$").unwrap());
static RE_NAMED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat (\d+) has a permanent named "([^"]+)"$"#).unwrap());
static RE_GRAVEYARD_NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat (\d+) sees a card named "([^"]+)" in their graveyard$"#).unwrap()
});
static RE_KEYWORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat (\d+) "([^"]+)" (has|does not have) the keyword (.+)$"#).unwrap()
});
static RE_STICKERS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^seat (\d+) "([^"]+)" has (\d+) stickers?$"#).unwrap());
static RE_CARD_STICKERS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^seat (\d+) (graveyard|exile) card "([^"]+)" has (\d+) stickers?$"#).unwrap()
});

fn counter(word: &str) -> CounterKind {
    match word {
        "poison" => CounterKind::Poison,
        "energy" => CounterKind::Energy,
        "ticket" => CounterKind::Ticket,
        _ => CounterKind::Experience,
    }
}

fn names(list: &str) -> Vec<String> {
    list.split(',')
        .map(|n| n.trim().trim_matches('"').to_string())
        .collect()
}

pub fn parse_game_step(kind: StepKind, rest: &str) -> Result<Option<GameStep>> {
    let num = |s: &str| -> Result<usize> { Ok(s.parse()?) };
    match kind {
        StepKind::Given => {
            if let Some(c) = RE_OPENING.captures(rest) {
                return Ok(Some(GameStep::OpeningHands(num(&c[1])?)));
            }
            if let Some(c) = RE_FORMAT.captures(rest) {
                return Ok(Some(GameStep::Format(c[1].to_lowercase())));
            }
            if let Some(c) = RE_STARTS.captures(rest) {
                return Ok(Some(GameStep::StartingPlayer(num(&c[1])?)));
            }
            if let Some(c) = RE_SET_COUNTERS.captures(rest) {
                return Ok(Some(GameStep::SetCounters(
                    num(&c[1])?,
                    counter(&c[2]),
                    c[3].parse()?,
                )));
            }
        }
        StepKind::When => {
            if let Some(c) = RE_KEEP.captures(rest) {
                return Ok(Some(GameStep::Keep(num(&c[1])?)));
            }
            if let Some(c) = RE_MULL.captures(rest) {
                return Ok(Some(GameStep::Mulligan(num(&c[1])?)));
            }
            if let Some(c) = RE_BOTTOM.captures(rest) {
                return Ok(Some(GameStep::Bottom(num(&c[1])?, names(&c[2]))));
            }
            if let Some(c) = RE_EXILE_DRAW.captures(rest) {
                return Ok(Some(GameStep::ExileAndDraw(
                    num(&c[1])?,
                    c[2].trim().trim_matches('"').to_string(),
                )));
            }
            if let Some(c) = RE_OPENING_PUT.captures(rest) {
                return Ok(Some(GameStep::OpeningHandCard(
                    num(&c[1])?,
                    c[2].trim().trim_matches('"').to_string(),
                )));
            }
            if let Some(c) = RE_OPENING_REVEAL.captures(rest) {
                return Ok(Some(GameStep::OpeningHandCard(
                    num(&c[1])?,
                    c[2].trim().trim_matches('"').to_string(),
                )));
            }
            if let Some(c) = RE_STICKER_POSITION.captures(rest) {
                return Ok(Some(GameStep::StickerPosition(num(&c[1])?, c[2].parse()?)));
            }
            if let Some(c) = RE_STICKER_CHOOSE.captures(rest) {
                return Ok(Some(GameStep::StickerChoose(num(&c[1])?, c[2].parse()?)));
            }
            if let Some(c) = RE_STICKER_TARGET.captures(rest) {
                return Ok(Some(GameStep::StickerTarget(
                    num(&c[1])?,
                    c[2].trim().to_string(),
                )));
            }
            if let Some(c) = RE_OPENING_DONE.captures(rest) {
                return Ok(Some(GameStep::OpeningHandDone(num(&c[1])?)));
            }
        }
        StepKind::Then => {
            if rest == "the game is not over" {
                return Ok(Some(GameStep::ExpectNotOver));
            }
            if let Some(c) = RE_GRAVEYARD_NAMED.captures(rest) {
                return Ok(Some(GameStep::ExpectGraveyardNamed(
                    num(&c[1])?,
                    c[2].to_string(),
                )));
            }
            if let Some(c) = RE_KEYWORD.captures(rest) {
                return Ok(Some(GameStep::ExpectKeyword(
                    num(&c[1])?,
                    c[2].to_string(),
                    c[4].to_string(),
                    &c[3] == "has",
                )));
            }
            if let Some(c) = RE_NAMED.captures(rest) {
                return Ok(Some(GameStep::ExpectNamed(num(&c[1])?, c[2].to_string())));
            }
            if let Some(c) = RE_CARD_STICKERS.captures(rest) {
                return Ok(Some(GameStep::ExpectCardStickers {
                    seat: num(&c[1])?,
                    exile: &c[2] == "exile",
                    name: c[3].to_string(),
                    count: c[4].parse()?,
                }));
            }
            if let Some(c) = RE_STICKERS.captures(rest) {
                return Ok(Some(GameStep::ExpectStickers(
                    num(&c[1])?,
                    c[2].to_string(),
                    c[3].parse()?,
                )));
            }
            if let Some(c) = RE_REVEALED_OPENING.captures(rest) {
                return Ok(Some(GameStep::ExpectRevealedOpening(
                    num(&c[1])?,
                    c[2].trim().trim_matches('"').to_string(),
                )));
            }
            if let Some(c) = RE_NO_REVEALED_OPENING.captures(rest) {
                return Ok(Some(GameStep::ExpectNoRevealedOpening(num(&c[1])?)));
            }
            if let Some(c) = RE_REFUSED_REVEAL_OPENING.captures(rest) {
                return Ok(Some(GameStep::ExpectRefusedRevealOpening(
                    num(&c[1])?,
                    c[2].trim().trim_matches('"').to_string(),
                )));
            }
            if let Some(c) = RE_COUNTERS.captures(rest) {
                return Ok(Some(GameStep::ExpectCounters(
                    num(&c[1])?,
                    counter(&c[3]),
                    c[2].parse()?,
                )));
            }
            if let Some(c) = RE_SIZE.captures(rest) {
                return Ok(Some(GameStep::ExpectZoneSize(
                    num(&c[1])?,
                    c[3].to_string(),
                    num(&c[2])?,
                )));
            }
            if let Some(c) = RE_TURN.captures(rest) {
                return Ok(Some(GameStep::ExpectTurn(c[1].parse()?, num(&c[2])?)));
            }
            if let Some(c) = RE_ASKED.captures(rest) {
                return Ok(Some(GameStep::ExpectAsked(num(&c[1])?, c[2].to_string())));
            }
        }
    }
    Ok(None)
}

pub fn execute_game_step(game: &mut Game, step: &GameStep) -> Result<()> {
    match step {
        GameStep::OpeningHands(count) => {
            game.config.starting_hand_size = *count;
            game.stage = GameStage::Mulligan;
            for seat in 0..game.players.len() {
                game.players[seat].hand.groups.clear();
                let mut next = game.next_group_id;
                let drawn = game.players[seat].library.pop_top(*count, || {
                    next += 1;
                    mtg_core::GroupId(next)
                });
                game.next_group_id = next;
                for group in drawn {
                    let gid = game.gen_group_id();
                    game.players[seat]
                        .hand
                        .insert(group.state, group.qty, false, gid);
                }
            }
            game.pending_request = None;
            game.advance();
        }
        GameStep::Format(name) => {
            let life = mtg_core::FormatConfig::starting_life_for(name, game.players.len())
                .ok_or_else(|| anyhow!("Unknown format '{name}'"))?;
            game.config.starting_life = mtg_core::Qty::from(life);
            for p in &mut game.players {
                p.life = mtg_core::Qty::from(life);
            }
        }
        GameStep::StartingPlayer(seat) => {
            game.starting_player = seat - 1;
            game.active_player = seat - 1;
        }
        GameStep::Keep(seat) => {
            expect_seat(game, *seat)?;
            game.submit(Decision::Keep).map_err(|e| anyhow!("{e}"))?;
            game.advance();
        }
        GameStep::Mulligan(seat) => {
            expect_seat(game, *seat)?;
            game.submit(Decision::Mulligan)
                .map_err(|e| anyhow!("{e}"))?;
            game.advance();
        }
        GameStep::Bottom(seat, cards) => {
            expect_seat(game, *seat)?;
            let mut ids = Vec::new();
            for name in cards {
                let id = find_card_in_hand(game, seat - 1, name)
                    .ok_or_else(|| anyhow!("'{name}' is not in the hand of seat {seat}"))?;
                ids.push(id);
            }
            game.submit(Decision::LondonMulliganBottom { card_ids: ids })
                .map_err(|e| anyhow!("{e}"))?;
            game.advance();
        }
        GameStep::ExileAndDraw(seat, name) => {
            expect_seat(game, *seat)?;
            let id = find_card_in_hand(game, seat - 1, name)
                .ok_or_else(|| anyhow!("'{name}' is not in the hand of seat {seat}"))?;
            game.submit(Decision::MulliganExileAndDraw { card_id: id })
                .map_err(|e| anyhow!("{e}"))?;
            game.advance();
        }
        GameStep::OpeningHandCard(seat, name) => {
            expect_seat(game, *seat)?;
            let id = find_card_in_hand(game, seat - 1, name)
                .ok_or_else(|| anyhow!("'{name}' is not in the hand of seat {seat}"))?;
            game.submit(Decision::OpeningHandAction { card_id: Some(id) })
                .map_err(|e| anyhow!("{e}"))?;
            game.advance();
        }
        GameStep::OpeningHandDone(seat) => {
            expect_seat(game, *seat)?;
            game.submit(Decision::OpeningHandAction { card_id: None })
                .map_err(|e| anyhow!("{e}"))?;
            game.advance();
        }
        GameStep::SetCounters(seat, kind, n) => {
            game.players[seat - 1]
                .counters
                .insert(*kind, mtg_core::Qty::from(*n));
        }
        GameStep::ExpectCounters(seat, kind, n) => {
            let actual = game.player_counter_count(seat - 1, *kind);
            if actual != mtg_core::Qty::from(*n) {
                return Err(anyhow!(
                    "Seat {seat} has {actual} {kind:?} counters, expected {n}"
                ));
            }
        }
        GameStep::ExpectZoneSize(seat, zone, n) => {
            let p = &game.players[seat - 1];
            let actual = match zone.as_str() {
                "hand" => p.hand.total_count(),
                "library" => p.library.total_count(),
                _ => p.graveyard.total_count(),
            };
            if actual != mtg_core::Qty::from(*n) {
                return Err(anyhow!(
                    "Seat {seat} has {actual} cards in the {zone}, expected {n}"
                ));
            }
        }
        GameStep::ExpectNotOver => {
            let over = game.check_state_based_actions().is_some()
                || matches!(game.stage, GameStage::Over(_))
                || game.players.iter().filter(|p| !p.lost).count() < 2;
            if over {
                return Err(anyhow!("The game is over, but it should go on"));
            }
        }
        GameStep::ExpectTurn(turn, seat) => {
            if game.turn_number != *turn || game.active_player != seat - 1 {
                return Err(anyhow!(
                    "It is turn {} and seat {} is the active player, expected turn {turn} and seat {seat}",
                    game.turn_number,
                    game.active_player + 1
                ));
            }
        }
        GameStep::ExpectAsked(seat, what) => {
            let ok = match (&game.pending_request, what.as_str()) {
                (Some(DecisionRequest::Mulligan { seat: s, .. }), "keep or mulligan") => {
                    *s == seat - 1
                }
                (Some(DecisionRequest::LondonMulliganBottom { seat: s, count, .. }), w) => {
                    *s == seat - 1 && w.starts_with(&format!("put {count} card"))
                }
                (
                    Some(DecisionRequest::OpeningHandActions { seat: s, .. }),
                    "take opening hand actions",
                ) => *s == seat - 1,
                (
                    Some(DecisionRequest::RevealDrawnCard { seat: s, .. }),
                    "reveal the drawn card",
                ) => *s == seat - 1,
                (Some(DecisionRequest::ChooseSticker { seat: s, .. }), "choose a sticker") => {
                    *s == seat - 1
                }
                (
                    Some(DecisionRequest::ChooseStickerTarget { seat: s, .. }),
                    "choose the permanent for the sticker",
                ) => *s == seat - 1,
                (
                    Some(DecisionRequest::ChooseStickerPosition { seat: s, .. }),
                    "choose where the sticker word goes",
                ) => *s == seat - 1,
                _ => false,
            };
            if !ok {
                return Err(anyhow!(
                    "Seat {seat} is not asked to {what}; pending request: {:?}",
                    game.pending_request
                ));
            }
        }
        GameStep::ExpectRevealedOpening(seat, name) => {
            let other = if *seat == 1 { 1 } else { 0 };
            let view = game.seat_view(other);
            let revealed = view.players[seat - 1]
                .revealed_opening_hand
                .as_ref()
                .map(|groups| {
                    groups.iter().any(|g| match &g.state.kind {
                        Some(mtg_core::ObjectKind::Card(cid)) => {
                            game.card_name(cid).eq_ignore_ascii_case(name)
                        }
                        _ => false,
                    })
                })
                .unwrap_or(false);
            if !revealed {
                return Err(anyhow!(
                    "Seat {seat} does not have '{name}' revealed in opening hand"
                ));
            }
        }
        GameStep::StickerChoose(_, sticker) => {
            game.submit(Decision::ChooseSticker { sticker: *sticker })
                .map_err(|e| anyhow!("Failed to choose the sticker: {e}"))?;
            let _ = game.advance();
        }
        GameStep::StickerTarget(_, name) => {
            let Some(DecisionRequest::ChooseStickerTarget { candidates, .. }) =
                game.pending_request.clone()
            else {
                return Err(anyhow!("No sticker target is asked for"));
            };
            let target = candidates
                .iter()
                .copied()
                .find(|id| {
                    game.battlefield.find(*id).is_some_and(|g| {
                        crate::runner::group_has_name(game, g, name)
                            || game
                                .compute_characteristics(g)
                                .name
                                .eq_ignore_ascii_case(name)
                    })
                })
                .ok_or_else(|| anyhow!("'{name}' is not a choice for the sticker"))?;
            game.submit(Decision::ChooseStickerTarget { target })
                .map_err(|e| anyhow!("Failed to choose the permanent: {e}"))?;
            let _ = game.advance();
        }
        GameStep::StickerPosition(_, position) => {
            game.submit(Decision::ChooseStickerPosition {
                position: *position,
            })
            .map_err(|e| anyhow!("Failed to choose the position: {e}"))?;
            let _ = game.advance();
        }
        GameStep::ExpectNamed(seat, name) => {
            let found = game.battlefield.groups.iter().any(|g| {
                let chars = game.compute_characteristics(g);
                chars.controller == seat - 1 && chars.name.eq_ignore_ascii_case(name)
            });
            if !found {
                return Err(anyhow!("Seat {seat} has no permanent named '{name}'"));
            }
        }
        GameStep::ExpectGraveyardNamed(seat, name) => {
            // The name as the seat's view shows it: with the words of its name stickers.
            let view = game.seat_view(seat - 1);
            let found = view.players[seat - 1].graveyard.iter().any(|g| {
                let printed = match &g.state.kind {
                    Some(mtg_core::object::ObjectKind::Card(id)) => game.card_name(id),
                    _ => String::new(),
                };
                let shown = g.state.current_name.clone().unwrap_or(printed);
                shown.eq_ignore_ascii_case(name)
            });
            if !found {
                return Err(anyhow!(
                    "Seat {seat} sees no card named '{name}' in the graveyard"
                ));
            }
        }
        GameStep::ExpectKeyword(seat, name, keyword, has) => {
            let wanted = mtg_ir::KeywordId::from_name(keyword)
                .ok_or_else(|| anyhow!("Unknown keyword '{keyword}'"))?;
            let chars = game
                .battlefield
                .groups
                .iter()
                .map(|g| game.compute_characteristics(g))
                .find(|c| c.controller == seat - 1 && c.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| anyhow!("Seat {seat} has no permanent named '{name}'"))?;
            if chars.keywords.contains(&wanted) != *has {
                return Err(anyhow!(
                    "'{name}' has the keywords {:?}, which is wrong for {keyword}",
                    chars.keywords
                ));
            }
        }
        GameStep::ExpectStickers(seat, name, count) => {
            let owned_elsewhere = game
                .exile
                .groups
                .iter()
                .chain(&game.players[seat - 1].graveyard.runs)
                .chain(&game.stack.runs)
                .filter(|g| g.state.owner.0 == seat - 1);
            let actual: usize = game
                .battlefield
                .groups
                .iter()
                .filter(|g| game.effective_controller(g) == seat - 1)
                .chain(owned_elsewhere)
                .filter(|g| crate::runner::group_has_name(game, g, name))
                .map(|g| g.state.stickers.len())
                .max()
                .unwrap_or(0);
            if actual != *count {
                return Err(anyhow!("'{name}' has {actual} stickers, expected {count}"));
            }
        }
        GameStep::ExpectCardStickers {
            seat,
            exile,
            name,
            count,
        } => {
            let groups: Vec<_> = if *exile {
                game.exile
                    .groups
                    .iter()
                    .filter(|g| g.state.owner.0 == seat - 1)
                    .collect()
            } else {
                game.players[seat - 1].graveyard.runs.iter().collect()
            };
            let cards: Vec<_> = groups
                .into_iter()
                .filter(|g| crate::runner::group_has_name(game, g, name))
                .collect();
            if cards.is_empty() {
                return Err(anyhow!("Seat {seat} has no card '{name}' there"));
            }
            let actual: usize = cards.iter().map(|g| g.state.stickers.len()).sum();
            if actual != *count {
                return Err(anyhow!("'{name}' has {actual} stickers, expected {count}"));
            }
        }
        GameStep::ExpectNoRevealedOpening(seat) => {
            let other = if *seat == 1 { 1 } else { 0 };
            let view = game.seat_view(other);
            let count = view.players[seat - 1]
                .revealed_opening_hand
                .as_ref()
                .map(|v| v.len())
                .unwrap_or(0);
            if count != 0 {
                return Err(anyhow!(
                    "Seat {seat} still has {count} revealed opening-hand card(s)"
                ));
            }
        }
        GameStep::ExpectRefusedRevealOpening(seat, name) => {
            let id = find_card_in_hand(game, seat - 1, name)
                .ok_or_else(|| anyhow!("'{name}' is not in the hand of seat {seat}"))?;
            let mut probe = game.clone();
            if probe
                .submit(Decision::OpeningHandAction { card_id: Some(id) })
                .is_ok()
            {
                return Err(anyhow!(
                    "Seat {seat} was allowed to reveal '{name}' again, expected refusal"
                ));
            }
        }
    }
    Ok(())
}

fn expect_seat(game: &Game, seat: usize) -> Result<()> {
    match game.pending_request.as_ref().and_then(|r| r.seat()) {
        Some(actual) if actual != seat - 1 => Err(anyhow!(
            "The step is for seat {seat}, but seat {} decides now",
            actual + 1
        )),
        _ => Ok(()),
    }
}

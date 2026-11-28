//! Replay keep policies and the pack writer thread.

use crate::runner::{GameRecord, splitmix64};
use mtg_core::decision::Decision;
use mtg_replay::{PackHeader, PackWriter, ReplayError, ReplayMeta};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::str::FromStr;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::JoinHandle;

/// Salt that separates the sample hash from the per game seeds.
const SAMPLE_SALT: u64 = 0x5851_f42d_4c95_7f2d;

/// One term of a `filter:` keep policy. All terms of a filter must match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterTerm {
    /// The sole winner played the deck with this slug.
    Winner(String),
    TurnsAtLeast(u32),
    TurnsAtMost(u32),
    Capped,
    MulligansAtLeast(u32),
    Errors,
    Seats(usize),
}

/// Which games of a run keep a replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeepPolicy {
    All,
    None,
    /// A deterministic sample of this many games, chosen from the run seed.
    Sample(u64),
    Filter(Vec<FilterTerm>),
}

impl FromStr for KeepPolicy {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.trim();
        match s {
            "all" => return Ok(Self::All),
            "none" => return Ok(Self::None),
            _ => {}
        }
        if let Some(n) = s.strip_prefix("sample:") {
            let n = n
                .trim()
                .parse::<u64>()
                .map_err(|_| format!("keep policy 'sample:' needs a game count, got '{n}'"))?;
            return Ok(Self::Sample(n));
        }
        if let Some(expr) = s.strip_prefix("filter:") {
            let mut terms = Vec::new();
            for raw in expr.split(',') {
                terms.push(parse_term(raw.trim())?);
            }
            return Ok(Self::Filter(terms));
        }
        Err(format!(
            "unknown keep policy '{s}' (use all, none, sample:<n> or filter:<terms>)"
        ))
    }
}

fn parse_number<T: FromStr>(term: &str, value: &str) -> Result<T, String> {
    value
        .trim()
        .parse::<T>()
        .map_err(|_| format!("filter term '{term}' needs a number"))
}

fn parse_term(term: &str) -> Result<FilterTerm, String> {
    if let Some(v) = term.strip_prefix("winner=") {
        if v.is_empty() {
            return Err("filter term 'winner=' needs a deck slug".to_string());
        }
        return Ok(FilterTerm::Winner(v.to_string()));
    }
    if let Some(v) = term.strip_prefix("turns>=") {
        return Ok(FilterTerm::TurnsAtLeast(parse_number(term, v)?));
    }
    if let Some(v) = term.strip_prefix("turns<=") {
        return Ok(FilterTerm::TurnsAtMost(parse_number(term, v)?));
    }
    if let Some(v) = term.strip_prefix("mulligans>=") {
        return Ok(FilterTerm::MulligansAtLeast(parse_number(term, v)?));
    }
    if let Some(v) = term.strip_prefix("seats=") {
        return Ok(FilterTerm::Seats(parse_number(term, v)?));
    }
    match term {
        "capped" => Ok(FilterTerm::Capped),
        "errors" => Ok(FilterTerm::Errors),
        _ => Err(format!("unknown filter term '{term}'")),
    }
}

/// Decides which games keep a replay.
#[derive(Clone, Debug)]
pub struct Keeper {
    policy: KeepPolicy,
    sample: HashSet<u64>,
    deck_slugs: Vec<String>,
}

impl Keeper {
    /// `deck_slugs` is indexed by the deck table index of the run.
    pub fn new(policy: KeepPolicy, run_seed: u64, games: u64, deck_slugs: Vec<String>) -> Self {
        let sample = match &policy {
            KeepPolicy::Sample(n) => sample_games(run_seed, games, *n),
            _ => HashSet::new(),
        };
        Self {
            policy,
            sample,
            deck_slugs,
        }
    }

    pub fn policy(&self) -> &KeepPolicy {
        &self.policy
    }

    pub fn keeps(&self, record: &GameRecord) -> bool {
        match &self.policy {
            KeepPolicy::All => true,
            KeepPolicy::None => false,
            KeepPolicy::Sample(_) => self.sample.contains(&record.game),
            KeepPolicy::Filter(terms) => terms.iter().all(|t| self.term_matches(t, record)),
        }
    }

    fn term_matches(&self, term: &FilterTerm, r: &GameRecord) -> bool {
        match term {
            FilterTerm::Winner(slug) => {
                let mut winners = r.seats.iter().filter(|s| s.placement == 1);
                match (winners.next(), winners.next()) {
                    (Some(w), None) => self
                        .deck_slugs
                        .get(w.deck)
                        .is_some_and(|d| d.eq_ignore_ascii_case(slug)),
                    _ => false,
                }
            }
            FilterTerm::TurnsAtLeast(n) => r.turns >= *n,
            FilterTerm::TurnsAtMost(n) => r.turns <= *n,
            FilterTerm::Capped => r.capped,
            FilterTerm::MulligansAtLeast(n) => r.seats.iter().any(|s| s.mulligans >= *n),
            FilterTerm::Errors => r.engine_error.is_some(),
            FilterTerm::Seats(n) => r.seats.len() == *n,
        }
    }
}

/// The `n` games of a run of `games` games with the smallest hash of the run seed.
pub fn sample_games(run_seed: u64, games: u64, n: u64) -> HashSet<u64> {
    if n >= games {
        return (0..games).collect();
    }
    let n = n as usize;
    if n == 0 {
        return HashSet::new();
    }
    let mut keyed: Vec<(u64, u64)> = (0..games)
        .map(|g| (splitmix64(run_seed ^ SAMPLE_SALT, g), g))
        .collect();
    keyed.select_nth_unstable(n - 1);
    keyed[..n].iter().map(|&(_, g)| g).collect()
}

/// The pack index entry of a game record.
pub fn meta_from_record(r: &GameRecord) -> ReplayMeta {
    ReplayMeta {
        game: r.game,
        seed: r.seed,
        decks: r.seats.iter().map(|s| s.deck as u32).collect(),
        bots: r.seats.iter().map(|s| s.bot.clone()).collect(),
        placements: r.seats.iter().map(|s| s.placement).collect(),
        starting_player: r.starting_player as u8,
        turns: r.turns,
        decisions: r.decisions,
        mulligans: r.seats.iter().map(|s| s.mulligans).collect(),
        capped: r.capped,
        engine_error: r.engine_error.is_some(),
    }
}

enum Item {
    Keep(Box<(ReplayMeta, Vec<Decision>)>),
    Skip,
}

/// A writer thread that stores kept games in a `.mtgpack` file in game number order.
///
/// Every game of the run must be reported with [`PackSink::offer`], kept or not,
/// so the thread can write in game order and a run gives the same file every time.
pub struct PackSink {
    tx: SyncSender<(u64, Item)>,
    handle: JoinHandle<Result<u64, ReplayError>>,
}

fn write_item(writer: &mut PackWriter, item: Item) -> Result<u64, ReplayError> {
    match item {
        Item::Keep(boxed) => {
            let (meta, decisions) = *boxed;
            writer.write_game(&meta, &decisions)?;
            Ok(1)
        }
        Item::Skip => Ok(0),
    }
}

impl PackSink {
    pub fn spawn(path: &Path, header: PackHeader) -> Result<Self, ReplayError> {
        let mut writer = PackWriter::create(path, header)?;
        let (tx, rx) = sync_channel::<(u64, Item)>(4096);
        let handle = std::thread::spawn(move || {
            let mut pending: BTreeMap<u64, Item> = BTreeMap::new();
            let mut next = 0u64;
            let mut written = 0u64;
            for (game, item) in rx {
                pending.insert(game, item);
                while let Some(item) = pending.remove(&next) {
                    written += write_item(&mut writer, item)?;
                    next += 1;
                }
            }
            for (_, item) in std::mem::take(&mut pending) {
                written += write_item(&mut writer, item)?;
            }
            writer.finish()?;
            Ok(written)
        });
        Ok(Self { tx, handle })
    }

    /// Reports one finished game. The decisions are written when `keep` is true.
    pub fn offer(&self, record: &GameRecord, keep: bool) {
        let item = if keep {
            Item::Keep(Box::new((
                meta_from_record(record),
                record.decision_list.clone(),
            )))
        } else {
            Item::Skip
        };
        // A send error means the writer failed; `finish` reports it.
        let _ = self.tx.send((record.game, item));
    }

    /// Waits for the writer and returns how many games it wrote.
    pub fn finish(self) -> Result<u64, ReplayError> {
        drop(self.tx);
        self.handle
            .join()
            .map_err(|_| ReplayError::InvalidData("pack writer thread panicked".to_string()))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::SeatRecord;

    fn record(game: u64, turns: u32, winner_deck: usize, mulls: u32) -> GameRecord {
        let seat = |deck: usize, bot: &str, m: u32| SeatRecord {
            deck,
            bot: bot.into(),
            placement: if winner_deck == deck { 1 } else { 2 },
            mulligans: m,
            refused_decisions: 0,
        };
        GameRecord {
            game,
            seed: game,
            seats: vec![seat(0, "heuristic", mulls), seat(1, "random", 0)],
            starting_player: 0,
            turns,
            decisions: turns * 10,
            capped: false,
            bot_loops: 0,
            engine_error: None,
            decision_list: Vec::new(),
        }
    }

    #[test]
    fn parses_policies() {
        assert_eq!("all".parse::<KeepPolicy>(), Ok(KeepPolicy::All));
        assert_eq!("none".parse::<KeepPolicy>(), Ok(KeepPolicy::None));
        assert_eq!(
            "sample:25".parse::<KeepPolicy>(),
            Ok(KeepPolicy::Sample(25))
        );
        assert_eq!(
            "filter:winner=red,turns>=5,turns<=9,capped,mulligans>=1,errors,seats=3"
                .parse::<KeepPolicy>(),
            Ok(KeepPolicy::Filter(vec![
                FilterTerm::Winner("red".into()),
                FilterTerm::TurnsAtLeast(5),
                FilterTerm::TurnsAtMost(9),
                FilterTerm::Capped,
                FilterTerm::MulligansAtLeast(1),
                FilterTerm::Errors,
                FilterTerm::Seats(3),
            ]))
        );
        assert!("sample:x".parse::<KeepPolicy>().is_err());
        assert!("filter:bogus".parse::<KeepPolicy>().is_err());
        assert!("filter:turns>=x".parse::<KeepPolicy>().is_err());
        assert!("some".parse::<KeepPolicy>().is_err());
    }

    #[test]
    fn sample_is_deterministic_and_exact() {
        let a = sample_games(7, 1000, 25);
        assert_eq!(a.len(), 25);
        assert_eq!(a, sample_games(7, 1000, 25));
        assert_ne!(a, sample_games(8, 1000, 25));
        assert_eq!(sample_games(7, 10, 50).len(), 10);
        assert!(sample_games(7, 10, 0).is_empty());
    }

    #[test]
    fn filters_keep_matching_games() {
        let slugs = vec!["red".to_string(), "green".to_string()];
        let keeper = |s: &str| Keeper::new(s.parse().unwrap(), 1, 10, slugs.clone());
        let games = [record(0, 4, 0, 0), record(1, 8, 1, 2), record(2, 12, 0, 1)];
        let kept = |k: &Keeper| -> Vec<u64> {
            games
                .iter()
                .filter(|g| k.keeps(g))
                .map(|g| g.game)
                .collect()
        };
        assert_eq!(kept(&keeper("all")), vec![0, 1, 2]);
        assert!(kept(&keeper("none")).is_empty());
        assert_eq!(kept(&keeper("filter:winner=red")), vec![0, 2]);
        assert_eq!(kept(&keeper("filter:winner=GREEN")), vec![1]);
        assert_eq!(kept(&keeper("filter:turns>=8")), vec![1, 2]);
        assert_eq!(kept(&keeper("filter:turns<=8")), vec![0, 1]);
        assert_eq!(kept(&keeper("filter:mulligans>=2")), vec![1]);
        assert_eq!(kept(&keeper("filter:winner=red,turns>=5")), vec![2]);
        assert_eq!(kept(&keeper("filter:seats=3")), Vec::<u64>::new());
        assert_eq!(kept(&keeper("filter:seats=2")), vec![0, 1, 2]);
        assert!(kept(&keeper("filter:capped")).is_empty());
        assert!(kept(&keeper("filter:errors")).is_empty());
    }
}

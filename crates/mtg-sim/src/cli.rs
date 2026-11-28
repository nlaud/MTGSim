//! The `run` and `replay export` subcommands.

use crate::bot::{Bot, HeuristicBot, RandomBot, SearchBot};
use crate::bots::ExternalBot;
use crate::decks::{LoadedDeck, build_catalog_for_decks, load_deck};
use crate::keep::{KeepPolicy, Keeper, PackSink};
use crate::output::{self, OutputFormat, RunInfo, Summary, Timing};
use crate::runner::{BatchSpec, BotFactory, Entrant, EntrantSchedule, GameCaps, run_batch};
use crate::stats::{Collector, StatsContext};
use clap::Args;
use mtg_cards::FormatKey;
use mtg_cards::db::CardDatabase;
use mtg_cards::decklist::parse_decklist;
use mtg_cards::validate::validate_deck;
use mtg_core::FormatConfig;
use mtg_core::qty::Qty;
use mtg_replay::{PackHeader, PackReader, encode_replay};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// File name of the pack inside a run folder.
pub const PACK_FILE: &str = "replays.mtgpack";

/// Options of `mtg-sim run`.
#[derive(Args, Debug, Clone)]
pub struct RunArgs {
    /// Deck slug in the data folder or path to a deck file. Repeat for several decks.
    #[arg(long, required = true, num_args = 1.., action = clap::ArgAction::Append)]
    pub deck: Vec<String>,

    /// Bot: random, heuristic, search[:rollouts=8,depth=2] or stdio:<command>.
    /// A stdio bot is a command line that plays through the line protocol of docs/bot-protocol.md.
    /// Give one for every deck, or one for all decks.
    #[arg(long, num_args = 1.., action = clap::ArgAction::Append, default_values_t = ["heuristic".to_string()])]
    pub bot: Vec<String>,

    /// Seats per game, 2 to 4.
    #[arg(long, default_value_t = 2)]
    pub players: usize,

    /// standard, pioneer, modern, legacy, vintage, commander, pauper or freeform.
    /// Every deck is checked for legality unless the format is freeform.
    #[arg(long, default_value = "freeform")]
    pub format: String,

    /// Number of games.
    #[arg(long, default_value_t = 100)]
    pub games: u64,

    /// Run seed. Every game derives its own seed from it.
    #[arg(long, default_value_t = 1)]
    pub seed: u64,

    /// Worker threads, one per core by default.
    #[arg(long)]
    pub threads: Option<usize>,

    /// Turn at which a game is stopped.
    #[arg(long, default_value_t = 60)]
    pub max_turns: u32,

    /// Decision count at which a game is stopped.
    #[arg(long, default_value_t = 20_000)]
    pub max_decisions: u32,

    /// Decisions one seat may make in one step before it counts as a bot loop and passes.
    #[arg(long, default_value_t = 200)]
    pub max_step_decisions: u32,

    /// Which games keep a replay: all, none, sample:<n> or filter:<terms>.
    /// Terms are comma joined: winner=<deck slug>, turns>=N, turns<=N, capped, mulligans>=N,
    /// errors, seats=N. The default is all with --out and none without.
    #[arg(long)]
    pub keep: Option<String>,

    /// Run folder for summary.json, matchups.csv, decks.csv, games.csv and replays.mtgpack.
    #[arg(long)]
    pub out: Option<PathBuf>,

    /// Summary printed on stdout: json, csv or table.
    #[arg(long, default_value = "table")]
    pub output: String,

    /// Folder with cards.sqlite.
    #[arg(long, default_value = ".cache")]
    pub cache_dir: PathBuf,

    /// Folder with the decks folder.
    #[arg(long, default_value = "data")]
    pub data_dir: PathBuf,

    /// Base of the replay viewer links.
    #[arg(long, default_value = "http://127.0.0.1:7878")]
    pub server_url: String,
}

/// Options of `mtg-sim replay export`.
#[derive(Args, Debug, Clone)]
pub struct ReplayExportArgs {
    /// Run folder written by `mtg-sim run --out`.
    #[arg(long)]
    pub run: PathBuf,

    /// Game number.
    #[arg(long)]
    pub game: u64,

    /// Output file: .mtgr for the compact format, .json for the readable replay file.
    #[arg(long)]
    pub out: PathBuf,
}

/// Options of `mtg-sim bench-check`.
#[derive(Args, Debug, Clone)]
pub struct BenchCheckArgs {
    /// Budget file with the minimum games per second.
    #[arg(long, default_value = "crates/mtg-sim/perf-budget.json")]
    pub budget: PathBuf,
}

/// The tracked performance budget.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct PerfBudget {
    pub workload: String,
    pub games: u64,
    pub threads: usize,
    pub min_games_per_second: f64,
}

/// A parsed `--bot` value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BotSpec {
    Random,
    Heuristic,
    Search {
        rollouts: usize,
        depth: u32,
    },
    /// A command run by the system shell for every seat, see [`ExternalBot`].
    Stdio {
        command: String,
    },
}

impl BotSpec {
    pub fn parse(spec: &str) -> Result<Self, String> {
        let (name, params) = match spec.split_once(':') {
            Some((n, p)) => (n, Some(p)),
            None => (spec, None),
        };
        match (name, params) {
            ("stdio", Some(command)) if !command.trim().is_empty() => Ok(Self::Stdio {
                command: command.trim().to_string(),
            }),
            ("stdio", _) => Err(format!(
                "stdio bot needs a command: stdio:<command> in '{spec}'"
            )),
            ("random", None) => Ok(Self::Random),
            ("heuristic", None) => Ok(Self::Heuristic),
            ("search", params) => {
                let mut rollouts = 8usize;
                let mut depth = 2u32;
                for part in params.into_iter().flat_map(|p| p.split(',')) {
                    let (k, v) = part
                        .split_once('=')
                        .ok_or_else(|| format!("bad search option '{part}' in '{spec}'"))?;
                    let bad = || format!("search option '{k}' needs a number in '{spec}'");
                    match k {
                        "rollouts" => rollouts = v.parse().map_err(|_| bad())?,
                        "depth" => depth = v.parse().map_err(|_| bad())?,
                        _ => return Err(format!("unknown search option '{k}' in '{spec}'")),
                    }
                }
                if rollouts == 0 {
                    return Err("search rollouts must be at least 1".to_string());
                }
                Ok(Self::Search { rollouts, depth })
            }
            _ => Err(format!(
                "unknown bot '{spec}' (use random, heuristic, search[:rollouts=8,depth=2] or stdio:<command>)"
            )),
        }
    }

    pub fn factory(&self) -> BotFactory {
        match self.clone() {
            Self::Random => Arc::new(|| Box::new(RandomBot::new()) as Box<dyn Bot>),
            Self::Heuristic => Arc::new(|| Box::new(HeuristicBot::new()) as Box<dyn Bot>),
            Self::Search { rollouts, depth } => {
                Arc::new(move || Box::new(SearchBot::with_params(rollouts, depth)) as Box<dyn Bot>)
            }
            Self::Stdio { command } => Arc::new(move || {
                // `check` has started the command once already, so starting it again works.
                let bot = ExternalBot::spawn(&command)
                    .unwrap_or_else(|e| panic!("cannot start bot '{command}': {e}"));
                Box::new(bot) as Box<dyn Bot>
            }),
        }
    }

    /// The name the bot reports, used to label entrants.
    pub fn label(&self) -> String {
        match self {
            // Naming the bot must not start the process.
            Self::Stdio { command } => format!("stdio:{command}"),
            _ => (self.factory())().name(),
        }
    }

    /// Checks that the bot can start, so a bad command fails the run before the first game.
    pub fn check(&self) -> Result<(), String> {
        if let Self::Stdio { command } = self {
            ExternalBot::spawn(command)
                .map(drop)
                .map_err(|e| format!("cannot start bot '{command}': {e}"))?;
        }
        Ok(())
    }
}

/// The format configuration for a format key and seat count.
pub fn format_config(format: FormatKey, players: usize) -> FormatConfig {
    FormatConfig {
        starting_life: Qty::from(if format == FormatKey::Commander {
            40
        } else {
            20
        }),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count: players,
    }
}

/// Slug of a `--deck` value: the file stem of a path, or the slug itself.
fn deck_slug(source: &str) -> String {
    let path = Path::new(source);
    if path.exists() {
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(source)
            .to_string()
    } else {
        source.to_string()
    }
}

/// Checks a deck against the legality rules of a format.
pub fn check_legality(
    db: &CardDatabase,
    deck: &LoadedDeck,
    slug: &str,
    format: FormatKey,
) -> Result<(), String> {
    if format == FormatKey::Freeform {
        return Ok(());
    }
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for oracle_id in &deck.cards {
        let detail = db
            .get_card(oracle_id)
            .map_err(|e| format!("card lookup failed for {oracle_id}: {e}"))?
            .ok_or_else(|| format!("card {oracle_id} not found"))?;
        *counts.entry(detail.name).or_insert(0) += 1;
    }
    let text: String = counts
        .iter()
        .map(|(name, n)| format!("{n} {name}\n"))
        .collect();
    let report = validate_deck(&parse_decklist(&text), format, Some(db));
    if report.problems.is_empty() {
        Ok(())
    } else {
        let lines: Vec<String> = report
            .problems
            .iter()
            .map(|p| format!("- {}", p.message))
            .collect();
        Err(format!(
            "deck '{slug}' is not legal in {}:\n{}",
            format.display_name(),
            lines.join("\n")
        ))
    }
}

/// Everything a run needs, resolved from the options.
pub struct RunPlan {
    pub spec: BatchSpec,
    pub deck_slugs: Vec<String>,
    pub entrant_labels: Vec<String>,
    pub format: FormatKey,
}

/// Loads decks and bots and builds the batch specification of a run.
pub fn plan_run(args: &RunArgs) -> Result<RunPlan, String> {
    if !(2..=4).contains(&args.players) {
        return Err(format!("--players must be 2 to 4, got {}", args.players));
    }
    let format = FormatKey::from_str_key(&args.format).ok_or_else(|| {
        format!(
            "unknown format '{}' (use standard, pioneer, modern, legacy, vintage, commander, pauper or freeform)",
            args.format
        )
    })?;
    let bots: Vec<BotSpec> = args
        .bot
        .iter()
        .map(|b| BotSpec::parse(b))
        .collect::<Result<_, _>>()?;
    for bot in &bots {
        bot.check()?;
    }
    if args.deck.len() != bots.len() && args.deck.len() != 1 && bots.len() != 1 {
        return Err(format!(
            "{} decks and {} bots: give one bot for every deck, or one bot for all",
            args.deck.len(),
            bots.len()
        ));
    }

    let db_path = args.cache_dir.join("cards.sqlite");
    if !db_path.exists() {
        return Err(format!(
            "card database {} not found (run `cargo xtask cards-update` or set --cache-dir)",
            db_path.display()
        ));
    }
    let db = CardDatabase::open(&db_path)
        .map_err(|e| format!("cannot open {}: {e}", db_path.display()))?;

    // Deck table: one entry per distinct --deck value.
    let mut sources: Vec<String> = Vec::new();
    let mut loaded: Vec<LoadedDeck> = Vec::new();
    let mut slugs: Vec<String> = Vec::new();
    let mut deck_of_arg: Vec<usize> = Vec::new();
    for source in &args.deck {
        if let Some(i) = sources.iter().position(|s| s == source) {
            deck_of_arg.push(i);
            continue;
        }
        let deck = load_deck(source, &args.data_dir, &db)?;
        let mut slug = deck_slug(source);
        if slugs.contains(&slug) {
            slug = format!("{slug}-{}", slugs.len() + 1);
        }
        check_legality(&db, &deck, &slug, format)?;
        deck_of_arg.push(sources.len());
        sources.push(source.clone());
        loaded.push(deck);
        slugs.push(slug);
    }

    let count = args.deck.len().max(bots.len());
    let mut entrants = Vec::with_capacity(count);
    for i in 0..count {
        let deck = deck_of_arg[if args.deck.len() == 1 { 0 } else { i }];
        let bot = &bots[if bots.len() == 1 { 0 } else { i }];
        entrants.push(Entrant::new(deck, bot.factory(), bot.label()));
    }
    let labels: Vec<String> = entrants.iter().map(|e| e.label.clone()).collect();
    let schedule = match entrants.len().cmp(&args.players) {
        std::cmp::Ordering::Equal => EntrantSchedule::Fixed(entrants),
        std::cmp::Ordering::Greater => EntrantSchedule::Pool(entrants),
        std::cmp::Ordering::Less if entrants.len() == 1 => {
            EntrantSchedule::Fixed(vec![entrants[0].clone(); args.players])
        }
        std::cmp::Ordering::Less => {
            return Err(format!(
                "{} decks cannot fill {} seats: give one deck for all seats, one per seat, or more than {} for round robin pods",
                entrants.len(),
                args.players,
                args.players
            ));
        }
    };

    let catalog = build_catalog_for_decks(&db, &loaded)?;
    let spec = BatchSpec {
        games: args.games,
        run_seed: args.seed,
        threads: args.threads,
        config: format_config(format, args.players),
        caps: GameCaps {
            max_turns: args.max_turns,
            max_decisions: args.max_decisions,
            max_step_decisions: args.max_step_decisions,
        },
        catalog,
        deck_table: loaded.iter().map(|d| d.cards.clone()).collect(),
        entrants: schedule,
    };
    Ok(RunPlan {
        spec,
        deck_slugs: slugs,
        entrant_labels: labels,
        format,
    })
}

/// Runs `mtg-sim run`.
pub fn run(args: RunArgs) -> Result<(), String> {
    let output: OutputFormat = args.output.parse()?;
    let keep_text = args
        .keep
        .clone()
        .unwrap_or_else(|| if args.out.is_some() { "all" } else { "none" }.to_string());
    let policy: KeepPolicy = keep_text.parse()?;
    if args.out.is_none() && policy != KeepPolicy::None {
        return Err("--keep needs --out, the run folder that holds the replays".to_string());
    }
    let plan = plan_run(&args)?;
    let spec = plan.spec;
    let run_name = args
        .out
        .as_deref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("run")
        .to_string();
    let ctx = StatsContext {
        deck_slugs: plan.deck_slugs.clone(),
        run_name,
        server_url: args.server_url.clone(),
    };

    let sink = match &args.out {
        Some(dir) => {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
            let mut bot_names: Vec<String> = plan.entrant_labels.clone();
            bot_names.sort();
            bot_names.dedup();
            let header = PackHeader::new(
                mtg_core::ENGINE_VERSION.to_string(),
                spec.config.clone(),
                spec.deck_table.clone(),
                bot_names,
            )
            .with_deck_names(plan.deck_slugs.clone());
            Some(
                PackSink::spawn(&dir.join(PACK_FILE), header)
                    .map_err(|e| format!("cannot write replays: {e}"))?,
            )
        }
        None => None,
    };
    let keeper = Keeper::new(
        policy.clone(),
        args.seed,
        args.games,
        plan.deck_slugs.clone(),
    );
    let threads = spec.threads.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
    });

    let mut collector = Collector::new();
    let total = args.games;
    let start = Instant::now();
    let mut last_report = start;
    let mut done = 0u64;
    run_batch(spec.clone(), |record| {
        let keep = keeper.keeps(&record);
        if let Some(sink) = &sink {
            sink.offer(&record, keep);
        }
        collector.add(&record, keep && sink.is_some());
        done += 1;
        if last_report.elapsed() >= Duration::from_secs(1) {
            last_report = Instant::now();
            report_progress(done, total, start.elapsed());
        }
    });
    let elapsed = start.elapsed();
    report_progress(done, total, elapsed);
    let kept_games = match sink {
        Some(sink) => sink
            .finish()
            .map_err(|e| format!("cannot write replays: {e}"))?,
        None => 0,
    };

    let finished = collector.finish(&ctx);
    let seconds = elapsed.as_secs_f64();
    let timing = Timing {
        seconds,
        games_per_second: if seconds > 0.0 {
            total as f64 / seconds
        } else {
            0.0
        },
        threads,
    };
    let mut bots = plan.entrant_labels.clone();
    bots.sort();
    bots.dedup();
    let info = RunInfo {
        engine_version: mtg_core::ENGINE_VERSION.to_string(),
        format: plan.format.display_name().to_lowercase(),
        players: args.players,
        games: total,
        seed: args.seed,
        max_turns: args.max_turns,
        max_decisions: args.max_decisions,
        keep: keep_text,
        kept_games,
        decks: plan.deck_slugs.clone(),
        bots,
    };
    if let Some(dir) = &args.out {
        output::write_run_files(dir, &info, &timing, &finished.stats, &finished.rows, &ctx)
            .map_err(|e| format!("cannot write run files: {e}"))?;
    }
    if finished.stats.errors.count > 0 {
        eprintln!(
            "warning: {} games ended in an engine error (games {})",
            finished.stats.errors.count, finished.stats.errors.game_ranges
        );
    }

    match output {
        OutputFormat::Json => {
            let summary = Summary {
                run: &info,
                timing: &timing,
                stats: &finished.stats,
            };
            let text = serde_json::to_string_pretty(&summary)
                .map_err(|e| format!("cannot write summary: {e}"))?;
            println!("{text}");
        }
        OutputFormat::Csv => print!("{}", output::decks_csv(&finished.stats)),
        OutputFormat::Table => print!("{}", output::table(&info, &timing, &finished.stats)),
    }
    Ok(())
}

fn report_progress(done: u64, total: u64, elapsed: Duration) {
    let secs = elapsed.as_secs_f64().max(1e-9);
    eprintln!(
        "games {done}/{total}  {:.1} games/s  {:.0}s",
        done as f64 / secs,
        secs
    );
}

/// Runs `mtg-sim replay export`.
pub fn replay_export(args: ReplayExportArgs) -> Result<(), String> {
    let pack_path = args.run.join(PACK_FILE);
    let reader = PackReader::open(&pack_path)
        .map_err(|e| format!("cannot open {}: {e}", pack_path.display()))?;
    let replay = reader
        .game_by_id(args.game)
        .map_err(|e| format!("game {} is not in {}: {e}", args.game, pack_path.display()))?;
    let extension = args
        .out
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase);
    let bytes = match extension.as_deref() {
        Some("mtgr") => encode_replay(&replay),
        Some("json") => {
            serde_json::to_vec_pretty(&replay).map_err(|e| format!("cannot encode replay: {e}"))?
        }
        _ => return Err("--out must end in .mtgr or .json".to_string()),
    };
    std::fs::write(&args.out, bytes)
        .map_err(|e| format!("cannot write {}: {e}", args.out.display()))?;
    eprintln!("wrote game {} to {}", args.game, args.out.display());
    Ok(())
}

/// Runs `mtg-sim bench-check`: a fixed workload that fails below the budget.
///
/// The workload is heuristic against heuristic, 2 seats, invented cards, one thread, so the
/// number does not depend on the core count of the machine.
/// Build with `--release`; a debug build is far below the budget.
pub fn bench_check(args: BenchCheckArgs) -> Result<(), String> {
    use crate::workload::{Workload, WorkloadBot};
    let text = std::fs::read_to_string(&args.budget)
        .map_err(|e| format!("cannot read {}: {e}", args.budget.display()))?;
    let budget: PerfBudget = serde_json::from_str(&text)
        .map_err(|e| format!("bad budget file {}: {e}", args.budget.display()))?;
    let workload = Workload::new()?;
    // Warm up caches and allocators before timing.
    workload.play(10, 0, WorkloadBot::Heuristic, budget.threads);
    let elapsed = workload.play(budget.games, 1, WorkloadBot::Heuristic, budget.threads);
    let measured = budget.games as f64 / elapsed.as_secs_f64().max(1e-9);
    println!(
        "{}: {} games in {:.2}s = {:.1} games/s (budget {:.1} games/s)",
        budget.workload,
        budget.games,
        elapsed.as_secs_f64(),
        measured,
        budget.min_games_per_second
    );
    if measured < budget.min_games_per_second {
        return Err(format!(
            "{measured:.1} games/s is below the budget of {:.1} games/s",
            budget.min_games_per_second
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bot_specs() {
        assert_eq!(BotSpec::parse("random"), Ok(BotSpec::Random));
        assert_eq!(BotSpec::parse("heuristic"), Ok(BotSpec::Heuristic));
        assert_eq!(
            BotSpec::parse("search"),
            Ok(BotSpec::Search {
                rollouts: 8,
                depth: 2
            })
        );
        assert_eq!(
            BotSpec::parse("search:rollouts=3,depth=1"),
            Ok(BotSpec::Search {
                rollouts: 3,
                depth: 1
            })
        );
        assert!(BotSpec::parse("search:rollouts=x").is_err());
        assert!(BotSpec::parse("search:speed=3").is_err());
        assert!(BotSpec::parse("search:rollouts=0").is_err());
        assert!(BotSpec::parse("magic").is_err());
        assert!(BotSpec::parse("random:1").is_err());
        assert_eq!(
            BotSpec::parse("stdio:C:/bots/my bot.exe --fast"),
            Ok(BotSpec::Stdio {
                command: "C:/bots/my bot.exe --fast".to_string()
            })
        );
        assert!(BotSpec::parse("stdio").is_err());
        assert!(BotSpec::parse("stdio:  ").is_err());
    }

    #[test]
    fn a_stdio_label_names_the_command_without_starting_it() {
        let spec = BotSpec::Stdio {
            command: "no-such-bot-program".to_string(),
        };
        assert_eq!(spec.label(), "stdio:no-such-bot-program");
    }

    #[test]
    fn labels_follow_the_bot_names() {
        assert_eq!(BotSpec::Random.label(), RandomBot::new().name());
        assert_eq!(
            BotSpec::Search {
                rollouts: 3,
                depth: 1
            }
            .label(),
            "search(r3,d1)"
        );
    }
}

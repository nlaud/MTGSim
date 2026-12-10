//! One run of the simulator, from its options to a finished run folder.
//!
//! `mtg-sim run` and the server both start runs here. A run can be stopped: the games already
//! started finish, and the run folder then holds the statistics and replays of the games played.

use crate::cli::{PACK_FILE, RunArgs, RunPlan, plan_run};
use crate::keep::{KeepPolicy, Keeper, PackSink};
use crate::output::{self, RunInfo, RunReport, Timing};
use crate::runner::run_batch_until;
use crate::stats::{Collector, StatsContext};
use mtg_replay::PackHeader;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Shared state of a run in progress: the games done so far, and a request to stop.
#[derive(Debug, Default)]
pub struct RunControl {
    stop: AtomicBool,
    done: AtomicU64,
}

impl RunControl {
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks the run to stop. Games already started still finish.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Games finished so far.
    pub fn games_done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }
}

/// A run with its decks loaded and its options checked, ready to execute.
pub struct PreparedRun {
    args: RunArgs,
    plan: RunPlan,
    policy: KeepPolicy,
    keep_text: String,
}

impl PreparedRun {
    pub fn args(&self) -> &RunArgs {
        &self.args
    }

    /// The slug of every deck of the run's deck table.
    pub fn deck_slugs(&self) -> &[String] {
        &self.plan.deck_slugs
    }

    /// The distinct bot labels of the run, sorted.
    pub fn bot_names(&self) -> Vec<String> {
        let mut bots = self.plan.entrant_labels.clone();
        bots.sort();
        bots.dedup();
        bots
    }
}

/// Checks the options of a run and loads its decks and bots.
pub fn prepare(args: RunArgs) -> Result<PreparedRun, String> {
    let keep_text = args
        .keep
        .clone()
        .unwrap_or_else(|| if args.out.is_some() { "all" } else { "none" }.to_string());
    let policy: KeepPolicy = keep_text.parse()?;
    if args.out.is_none() && policy != KeepPolicy::None {
        return Err("--keep needs --out, the run folder that holds the replays".to_string());
    }
    let plan = plan_run(&args)?;
    Ok(PreparedRun {
        args,
        plan,
        policy,
        keep_text,
    })
}

/// Plays the games of a run and writes its run folder, when it has one.
///
/// `on_game` gets the games done and the time spent after every game. A stopped run is complete
/// for the games it played: the report says that it stopped.
pub fn execute(
    prepared: PreparedRun,
    control: &RunControl,
    mut on_game: impl FnMut(u64, Duration),
) -> Result<RunReport, String> {
    let bots = prepared.bot_names();
    let PreparedRun {
        args,
        plan,
        policy,
        keep_text,
    } = prepared;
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
            let header = PackHeader::new(
                mtg_core::ENGINE_VERSION.to_string(),
                spec.config.clone(),
                spec.deck_table.clone(),
                bots.clone(),
            )
            .with_commanders(spec.commander_table.clone(), spec.companion_table.clone())
            .with_deck_names(plan.deck_names.clone());
            Some(
                PackSink::spawn(&dir.join(PACK_FILE), header)
                    .map_err(|e| format!("cannot write replays: {e}"))?,
            )
        }
        None => None,
    };
    let keeper = Keeper::new(policy, args.seed, args.games, plan.deck_slugs.clone());
    let threads = spec.threads.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
    });

    let mut collector = Collector::new();
    let start = Instant::now();
    run_batch_until(spec, &control.stop, |record| {
        let keep = keeper.keeps(&record);
        if let Some(sink) = &sink {
            sink.offer(&record, keep);
        }
        collector.add(&record, keep && sink.is_some());
        let done = control.done.fetch_add(1, Ordering::Relaxed) + 1;
        on_game(done, start.elapsed());
    });
    let elapsed = start.elapsed();
    let kept_games = match sink {
        Some(sink) => sink
            .finish()
            .map_err(|e| format!("cannot write replays: {e}"))?,
        None => 0,
    };

    let played = collector.len() as u64;
    let finished = collector.finish(&ctx);
    let seconds = elapsed.as_secs_f64();
    let report = RunReport {
        run: RunInfo {
            engine_version: mtg_core::ENGINE_VERSION.to_string(),
            format: plan.format.display_name().to_lowercase(),
            players: args.players,
            games: args.games,
            stopped: played < args.games,
            seed: args.seed,
            max_turns: args.max_turns,
            max_decisions: args.max_decisions,
            keep: keep_text,
            kept_games,
            decks: plan.deck_slugs.clone(),
            deck_names: plan.deck_names.clone(),
            bots,
        },
        timing: Timing {
            seconds,
            games_per_second: if seconds > 0.0 {
                played as f64 / seconds
            } else {
                0.0
            },
            threads,
        },
        stats: finished.stats,
    };
    if let Some(dir) = &args.out {
        output::write_run_files(dir, &report, &finished.rows, &ctx)
            .map_err(|e| format!("cannot write run files: {e}"))?;
    }
    Ok(report)
}

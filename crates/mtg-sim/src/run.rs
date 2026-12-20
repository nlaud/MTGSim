use crate::cli::{PACK_FILE, RunArgs, RunPlan, plan_run};
use crate::keep::{KeepPolicy, Keeper, PackSink};
use crate::output::{self, RunInfo, RunReport, Timing};
use crate::runner::run_batch_with_activity;
use crate::stats::{Collector, StatsContext};
use mtg_replay::PackHeader;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub struct RunControl {
    stop: AtomicBool,
    done: AtomicU64,
}

impl RunControl {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub fn games_done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }
}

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

    pub fn deck_slugs(&self) -> &[String] {
        &self.plan.deck_slugs
    }

    pub fn bot_names(&self) -> Vec<String> {
        let mut bots = self.plan.entrant_labels.clone();
        bots.sort();
        bots.dedup();
        bots
    }
}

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
            let keeper = Keeper::new(policy, args.seed, args.games, plan.deck_slugs.clone());
            Some(
                PackSink::spawn(&dir.join(PACK_FILE), header, keeper)
                    .map_err(|e| format!("cannot write replays: {e}"))?,
            )
        }
        None => None,
    };
    let threads = spec.threads.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
    });

    let mut collector = Collector::new();
    let record_activity = args.activity_report.is_some();
    let catalog = Arc::clone(&spec.catalog);
    let mut merged_activity = mtg_core::ActivityRecorder::default();
    let start = Instant::now();
    run_batch_with_activity(spec, &control.stop, record_activity, |record, activity| {
        let kept = sink.as_ref().is_some_and(|sink| sink.add_game(&record));
        collector.add(&record, kept);
        if let Some(act) = activity {
            merged_activity.merge(&act);
        }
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
            requested_games: args.games,
            stopped: played < args.games,
            seed: args.seed,
            max_turns: args.max_turns,
            max_decisions: args.max_decisions,
            keep: keep_text,
            kept_games,
            decks: plan.deck_slugs.clone(),
            deck_names: plan.deck_names.clone(),
            deck_colors: plan.deck_colors.clone(),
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
    if let Some(path) = &args.activity_report {
        for def in catalog.all_cards() {
            merged_activity.register_card_def(def);
        }
        let activity_report = merged_activity.report();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        let json = serde_json::to_vec_pretty(&activity_report)
            .map_err(|e| format!("cannot encode activity report: {e}"))?;
        std::fs::write(path, json).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        println!("{}", mtg_core::format_activity_summary(&activity_report));
        println!("Activity report written to {}", path.display());
    }
    Ok(report)
}

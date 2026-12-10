//! Rendering of run results: JSON, CSV and table output and the run folder files.

use crate::stats::{GameRow, Stats, StatsContext};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::Path;
use std::str::FromStr;

/// The format of the summary printed on stdout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputFormat {
    Json,
    Csv,
    Table,
}

impl FromStr for OutputFormat {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "json" => Ok(Self::Json),
            "csv" => Ok(Self::Csv),
            "table" => Ok(Self::Table),
            _ => Err(format!("unknown output '{s}' (use json, csv or table)")),
        }
    }
}

/// Facts about the run that the summary repeats.
#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct RunInfo {
    pub engine_version: String,
    pub format: String,
    pub players: usize,
    /// Games the run was asked to play.
    #[ts(type = "number")]
    pub games: u64,
    /// The run was stopped before it played all its games. The statistics count the games played.
    #[serde(default)]
    pub stopped: bool,
    #[ts(type = "number")]
    pub seed: u64,
    pub max_turns: u32,
    pub max_decisions: u32,
    pub keep: String,
    #[ts(type = "number")]
    pub kept_games: u64,
    /// The slug of each deck of the deck table: what the statistics name the decks by.
    pub decks: Vec<String>,
    /// The name of each deck, in the order of `decks`, to show. Empty in a summary written
    /// before runs kept the names.
    #[serde(default)]
    pub deck_names: Vec<String>,
    pub bots: Vec<String>,
}

/// Wall clock facts, kept apart so the rest of the summary is the same on every run.
#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct Timing {
    pub seconds: f64,
    pub games_per_second: f64,
    pub threads: usize,
}

/// The summary of a finished run: the `summary.json` file of its folder.
#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct RunReport {
    pub run: RunInfo,
    pub timing: Timing,
    pub stats: Stats,
}

/// The file name of the summary inside a run folder.
pub const SUMMARY_FILE: &str = "summary.json";

impl RunReport {
    /// Reads the `summary.json` file of a run folder.
    pub fn read(dir: &Path) -> std::io::Result<Self> {
        let bytes = std::fs::read(dir.join(SUMMARY_FILE))?;
        serde_json::from_slice(&bytes).map_err(std::io::Error::other)
    }
}

/// Quotes a CSV field when needed.
pub fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn csv_row(fields: &[String]) -> String {
    let mut line = fields
        .iter()
        .map(|f| csv_field(f))
        .collect::<Vec<_>>()
        .join(",");
    line.push('\n');
    line
}

fn num(value: f64) -> String {
    format!("{value:.4}")
}

fn opt(value: Option<String>) -> String {
    value.unwrap_or_default()
}

/// `decks.csv`: one row per deck (and bot).
pub fn decks_csv(stats: &Stats) -> String {
    let mut out = csv_row(&[
        "deck".into(),
        "bot".into(),
        "games".into(),
        "wins".into(),
        "draws".into(),
        "losses".into(),
        "win_rate".into(),
        "win_ci_low".into(),
        "win_ci_high".into(),
        "avg_placement".into(),
        "placement_counts".into(),
        "mean_mulligans".into(),
        "keep_rate_on_7".into(),
        "game_ranges".into(),
        "first_kept_game".into(),
        "link".into(),
    ]);
    for d in &stats.decks {
        out.push_str(&csv_row(&[
            d.deck.clone(),
            d.bot.clone(),
            d.games.to_string(),
            d.wins.to_string(),
            d.draws.to_string(),
            d.losses.to_string(),
            num(d.win_rate),
            num(d.win_ci_low),
            num(d.win_ci_high),
            num(d.avg_placement),
            d.placement_counts
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join("/"),
            num(d.mean_mulligans),
            num(d.keep_rate_on_7),
            d.set.game_ranges.clone(),
            opt(d.set.first_kept_game.map(|g| g.to_string())),
            opt(d.set.link.clone()),
        ]));
    }
    out
}

/// `matchups.csv`: one row per pair of subjects.
pub fn matchups_csv(stats: &Stats) -> String {
    let mut out = csv_row(&[
        "a".into(),
        "b".into(),
        "games".into(),
        "a_wins".into(),
        "b_wins".into(),
        "ties".into(),
        "a_win_rate".into(),
        "a_ci_low".into(),
        "a_ci_high".into(),
        "mirror".into(),
        "turns_mean".into(),
        "turns_median".into(),
        "turns_p90".into(),
        "game_ranges".into(),
        "first_kept_game".into(),
        "link".into(),
    ]);
    for m in &stats.matchups {
        out.push_str(&csv_row(&[
            m.a.clone(),
            m.b.clone(),
            m.games.to_string(),
            m.a_wins.to_string(),
            m.b_wins.to_string(),
            m.ties.to_string(),
            num(m.a_win_rate),
            num(m.a_ci_low),
            num(m.a_ci_high),
            m.mirror.to_string(),
            num(m.turns.mean),
            num(m.turns.median),
            num(m.turns.p90),
            m.set.game_ranges.clone(),
            opt(m.set.first_kept_game.map(|g| g.to_string())),
            opt(m.set.link.clone()),
        ]));
    }
    out
}

/// `games.csv`: one row per game with its viewer link when a replay was kept.
pub fn games_csv(rows: &[GameRow], deck_slugs: &[String], ctx: &StatsContext) -> String {
    let mut out = csv_row(&[
        "game".into(),
        "seed".into(),
        "decks".into(),
        "bots".into(),
        "placements".into(),
        "starting_player".into(),
        "turns".into(),
        "decisions".into(),
        "mulligans".into(),
        "capped".into(),
        "bot_loops".into(),
        "engine_error".into(),
        "kept".into(),
        "link".into(),
        "error_message".into(),
    ]);
    let join = |items: Vec<String>| items.join("|");
    for r in rows {
        out.push_str(&csv_row(&[
            r.game.to_string(),
            r.seed.to_string(),
            join(
                r.decks
                    .iter()
                    .map(|&d| deck_slugs.get(d).cloned().unwrap_or_else(|| d.to_string()))
                    .collect(),
            ),
            join(r.bots.clone()),
            join(r.placements.iter().map(u8::to_string).collect()),
            r.starting_player.to_string(),
            r.turns.to_string(),
            r.decisions.to_string(),
            join(r.mulligans.iter().map(u32::to_string).collect()),
            r.capped.to_string(),
            r.bot_loops.to_string(),
            r.error.is_some().to_string(),
            r.kept.to_string(),
            if r.kept {
                ctx.link(r.game)
            } else {
                String::new()
            },
            r.error.clone().unwrap_or_default(),
        ]));
    }
    out
}

fn pct(value: f64) -> String {
    format!("{:.1}%", value * 100.0)
}

/// A readable table of the run summary.
pub fn table(info: &RunInfo, timing: &Timing, stats: &Stats) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} games, {} seats, seed {}, {} ({:.1} games/s on {} threads)",
        info.games, info.players, info.seed, info.format, timing.games_per_second, timing.threads
    );
    let _ = writeln!(
        out,
        "capped: {}  bot loops: {}  engine errors: {}  replays kept: {}",
        stats.capped.count, stats.bot_loops.count, stats.errors.count, info.kept_games
    );
    let _ = writeln!(out);
    let width = stats
        .decks
        .iter()
        .map(|d| d.label.len())
        .max()
        .unwrap_or(4)
        .max(4);
    let _ = writeln!(
        out,
        "{:<width$}  {:>7}  {:>7}  {:>6}  {:>6}  {:>16}  {:>8}",
        "deck", "games", "wins", "draws", "win", "95% interval", "avg place"
    );
    for d in &stats.decks {
        let _ = writeln!(
            out,
            "{:<width$}  {:>7}  {:>7}  {:>6}  {:>6}  {:>16}  {:>8.2}",
            d.label,
            d.games,
            d.wins,
            d.draws,
            pct(d.win_rate),
            format!("{} - {}", pct(d.win_ci_low), pct(d.win_ci_high)),
            d.avg_placement,
        );
    }
    if !stats.turn_order.is_empty() {
        let _ = writeln!(out, "\nturn order");
        for o in &stats.turn_order {
            let _ = writeln!(
                out,
                "  {:<12} {:>7} seats  win {:>6}  ({} - {})",
                o.label,
                o.seats,
                pct(o.win_rate),
                pct(o.win_ci_low),
                pct(o.win_ci_high)
            );
        }
    }
    let l = &stats.length;
    let _ = writeln!(
        out,
        "\nlength  turns mean {:.1} median {:.1} p90 {:.1}  decisions mean {:.0} median {:.0} p90 {:.0}",
        l.turns.mean,
        l.turns.median,
        l.turns.p90,
        l.decisions.mean,
        l.decisions.median,
        l.decisions.p90
    );
    let _ = writeln!(
        out,
        "mulligans  mean per seat {:.3}  keep rate on 7 {}",
        stats.mulligans.mean_per_seat,
        pct(stats.mulligans.keep_rate_on_7)
    );
    if let Some(m) = &stats.matrix {
        let _ = writeln!(
            out,
            "\nmatchup matrix (row deck win rate against column deck)"
        );
        let w = m.labels.iter().map(String::len).max().unwrap_or(4);
        let _ = write!(out, "{:<w$}", "");
        for l in &m.labels {
            let _ = write!(out, "  {l:>w$}");
        }
        let _ = writeln!(out);
        for (i, row) in m.win_rates.iter().enumerate() {
            let _ = write!(out, "{:<w$}", m.labels[i]);
            for cell in row {
                let text = cell.map_or("-".to_string(), pct);
                let _ = write!(out, "  {text:>w$}");
            }
            let _ = writeln!(out);
        }
    } else if !stats.matchups.is_empty() {
        let _ = writeln!(out, "\nmatchups");
        for m in &stats.matchups {
            if m.a == m.b {
                let _ = writeln!(
                    out,
                    "  {} mirror: {} - {} - {} ties on the play ({}, {} - {}), turns mean {:.1}",
                    m.a,
                    m.a_wins,
                    m.b_wins,
                    m.ties,
                    pct(m.a_win_rate),
                    pct(m.a_ci_low),
                    pct(m.a_ci_high),
                    m.turns.mean
                );
            } else {
                let _ = writeln!(
                    out,
                    "  {} vs {}: {} - {} - {} ties ({}, {} - {}), turns mean {:.1}",
                    m.a,
                    m.b,
                    m.a_wins,
                    m.b_wins,
                    m.ties,
                    pct(m.a_win_rate),
                    pct(m.a_ci_low),
                    pct(m.a_ci_high),
                    m.turns.mean
                );
            }
        }
    }
    let mirrors: Vec<_> = stats.matchups.iter().filter(|m| m.a == m.b).collect();
    if stats.matrix.is_some() && !mirrors.is_empty() {
        let _ = writeln!(
            out,
            "
mirrors"
        );
        for m in mirrors {
            let _ = writeln!(
                out,
                "  {}: {} games, on the play wins {} ({} - {}), turns mean {:.1}",
                m.a,
                m.games,
                pct(m.a_win_rate),
                pct(m.a_ci_low),
                pct(m.a_ci_high),
                m.turns.mean
            );
        }
    }
    out
}

/// Writes `summary.json`, `decks.csv`, `matchups.csv` and `games.csv` into the run folder.
///
/// `summary.json` is written last, under a temporary name first: a folder with a summary always
/// holds the complete run.
pub fn write_run_files(
    dir: &Path,
    report: &RunReport,
    rows: &[GameRow],
    ctx: &StatsContext,
) -> std::io::Result<()> {
    std::fs::write(dir.join("decks.csv"), decks_csv(&report.stats))?;
    std::fs::write(dir.join("matchups.csv"), matchups_csv(&report.stats))?;
    std::fs::write(dir.join("games.csv"), games_csv(rows, &ctx.deck_slugs, ctx))?;
    let json = serde_json::to_vec_pretty(report)
        .map_err(|e| std::io::Error::other(format!("summary json: {e}")))?;
    let partial = dir.join(format!("{SUMMARY_FILE}.partial"));
    std::fs::write(&partial, json)?;
    std::fs::rename(partial, dir.join(SUMMARY_FILE))
}

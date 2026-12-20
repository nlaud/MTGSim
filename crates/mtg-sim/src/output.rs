use crate::stats::{GameRow, Stats, StatsContext};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::Path;
use std::str::FromStr;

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

/// How many mana symbols of each color the cards of a deck have in their costs.
/// A hybrid or Phyrexian symbol counts once for each color it can be paid with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct ColorWeights {
    pub white: u32,
    pub blue: u32,
    pub black: u32,
    pub red: u32,
    pub green: u32,
    pub colorless: u32,
}

impl ColorWeights {
    pub fn add_cost(&mut self, cost: &mtg_ir::mana::ManaCost) {
        self.white += cost.white;
        self.blue += cost.blue;
        self.black += cost.black;
        self.red += cost.red;
        self.green += cost.green;
        self.colorless += cost.colorless;
        let symbols = cost
            .hybrid
            .iter()
            .flat_map(|&(a, b)| [a, b])
            .chain(cost.phyrexian.iter().copied());
        for color in symbols {
            *self.slot(color) += 1;
        }
    }

    fn slot(&mut self, color: mtg_ir::mana::ManaColor) -> &mut u32 {
        use mtg_ir::mana::ManaColor;
        match color {
            ManaColor::White => &mut self.white,
            ManaColor::Blue => &mut self.blue,
            ManaColor::Black => &mut self.black,
            ManaColor::Red => &mut self.red,
            ManaColor::Green => &mut self.green,
            ManaColor::Colorless => &mut self.colorless,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct RunInfo {
    pub engine_version: String,
    pub format: String,
    pub players: usize,
    #[ts(type = "number")]
    #[serde(rename = "games")]
    pub requested_games: u64,
    #[serde(default)]
    pub stopped: bool,
    #[ts(type = "number")]
    pub seed: u64,
    pub max_turns: u32,
    pub max_decisions: u32,
    pub keep: String,
    #[ts(type = "number")]
    pub kept_games: u64,
    pub decks: Vec<String>,
    #[serde(default)]
    pub deck_names: Vec<String>,
    #[serde(default)]
    pub deck_colors: Vec<ColorWeights>,
    pub bots: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct Timing {
    pub seconds: f64,
    pub games_per_second: f64,
    pub threads: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct RunReport {
    pub run: RunInfo,
    pub timing: Timing,
    pub stats: Stats,
}

pub const SUMMARY_FILE: &str = "summary.json";

impl RunReport {
    pub fn read(dir: &Path) -> std::io::Result<Self> {
        let bytes = std::fs::read(dir.join(SUMMARY_FILE))?;
        serde_json::from_slice(&bytes).map_err(std::io::Error::other)
    }
}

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
            opt(m.turns.as_ref().map(|t| num(t.mean))),
            opt(m.turns.as_ref().map(|t| num(t.median))),
            opt(m.turns.as_ref().map(|t| num(t.p90))),
            m.set.game_ranges.clone(),
            opt(m.set.first_kept_game.map(|g| g.to_string())),
            opt(m.set.link.clone()),
        ]));
    }
    out
}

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

pub fn table(info: &RunInfo, timing: &Timing, stats: &Stats) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} games, {} seats, seed {}, {} ({:.1} games/s on {} threads)",
        info.requested_games,
        info.players,
        info.seed,
        info.format,
        timing.games_per_second,
        timing.threads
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
    let wide = stats.decks.len() >= 3;
    if let Some(m) = stats.matrix.as_ref().filter(|_| wide) {
        let _ = writeln!(
            out,
            "\nmatchup matrix (win rate of the row deck in games with the column deck as an opponent)"
        );
        let w = m.labels.iter().map(String::len).max().unwrap_or(4);
        let _ = write!(out, "{:<w$}", "");
        for l in &m.labels {
            let _ = write!(out, "  {l:>w$}");
        }
        let _ = writeln!(out);
        for (i, (wins, games)) in m.wins.iter().zip(&m.games).enumerate() {
            let _ = write!(out, "{:<w$}", m.labels[i]);
            for (&won, &played) in wins.iter().zip(games) {
                let text = if played == 0 {
                    "-".to_string()
                } else {
                    pct(won as f64 / played as f64)
                };
                let _ = write!(out, "  {text:>w$}");
            }
            let _ = writeln!(out);
        }
    } else if !stats.matchups.is_empty() {
        let _ = writeln!(out, "\nmatchups");
        for m in &stats.matchups {
            let mean_turns = m
                .turns
                .as_ref()
                .map_or_else(|| "-".to_string(), |t| format!("{:.1}", t.mean));
            if m.a == m.b {
                let _ = writeln!(
                    out,
                    "  {} mirror: {} - {} - {} ties on the play ({}, {} - {}), turns mean {}",
                    m.a,
                    m.a_wins,
                    m.b_wins,
                    m.ties,
                    pct(m.a_win_rate),
                    pct(m.a_ci_low),
                    pct(m.a_ci_high),
                    mean_turns
                );
            } else {
                let _ = writeln!(
                    out,
                    "  {} vs {}: {} - {} - {} ties ({}, {} - {}), turns mean {}",
                    m.a,
                    m.b,
                    m.a_wins,
                    m.b_wins,
                    m.ties,
                    pct(m.a_win_rate),
                    pct(m.a_ci_low),
                    pct(m.a_ci_high),
                    mean_turns
                );
            }
        }
    }
    let mirrors: Vec<_> = stats.matchups.iter().filter(|m| m.a == m.b).collect();
    if wide && !mirrors.is_empty() {
        let _ = writeln!(
            out,
            "
mirrors"
        );
        for m in mirrors {
            let mean_turns = m
                .turns
                .as_ref()
                .map_or_else(|| "-".to_string(), |t| format!("{:.1}", t.mean));
            let _ = writeln!(
                out,
                "  {}: {} games, on the play wins {} ({} - {}), turns mean {}",
                m.a,
                m.games,
                pct(m.a_win_rate),
                pct(m.a_ci_low),
                pct(m.a_ci_high),
                mean_turns
            );
        }
    }
    out
}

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

#[cfg(test)]
mod color_weight_tests {
    use super::ColorWeights;
    use mtg_ir::mana::{ManaColor, ManaCost};

    #[test]
    fn counts_colored_symbols_and_each_color_of_a_hybrid_or_phyrexian_symbol() {
        let mut weights = ColorWeights::default();
        weights.add_cost(&ManaCost {
            generic: 3,
            white: 1,
            red: 2,
            hybrid: vec![(ManaColor::Blue, ManaColor::Red)],
            phyrexian: vec![ManaColor::Green],
            ..ManaCost::default()
        });
        weights.add_cost(&ManaCost {
            red: 1,
            colorless: 1,
            ..ManaCost::default()
        });
        assert_eq!(
            weights,
            ColorWeights {
                white: 1,
                blue: 1,
                black: 0,
                red: 4,
                green: 1,
                colorless: 1,
            }
        );
    }
}

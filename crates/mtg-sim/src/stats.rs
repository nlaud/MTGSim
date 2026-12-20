use crate::runner::GameRecord;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const Z95: f64 = 1.959_963_984_540_054;

pub fn wilson_interval(wins: u64, n: u64) -> (f64, f64) {
    if n == 0 {
        return (0.0, 0.0);
    }
    let n = n as f64;
    let p = wins as f64 / n;
    let z2 = Z95 * Z95;
    let denom = 1.0 + z2 / n;
    let centre = (p + z2 / (2.0 * n)) / denom;
    let half = Z95 * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt() / denom;
    ((centre - half).max(0.0), (centre + half).min(1.0))
}

pub fn format_ranges(games: &[u64]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < games.len() {
        let start = games[i];
        let mut end = start;
        while i + 1 < games.len() && games[i + 1] == end + 1 {
            i += 1;
            end = games[i];
        }
        if !out.is_empty() {
            out.push(',');
        }
        if start == end {
            out.push_str(&start.to_string());
        } else {
            out.push_str(&format!("{start}-{end}"));
        }
        i += 1;
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameRow {
    pub game: u64,
    pub seed: u64,
    pub decks: Vec<usize>,
    pub bots: Vec<String>,
    pub placements: Vec<u8>,
    pub mulligans: Vec<u32>,
    pub starting_player: usize,
    pub turns: u32,
    pub decisions: u32,
    pub capped: bool,
    pub bot_loops: u32,
    pub error: Option<String>,
    pub kept: bool,
}

impl GameRow {
    pub fn from_record(record: &GameRecord, kept: bool) -> Self {
        Self {
            game: record.game,
            seed: record.seed,
            decks: record.seats.iter().map(|s| s.deck).collect(),
            bots: record.seats.iter().map(|s| s.bot.clone()).collect(),
            placements: record.seats.iter().map(|s| s.placement).collect(),
            mulligans: record.seats.iter().map(|s| s.mulligans).collect(),
            starting_player: record.starting_player,
            turns: record.turns,
            decisions: record.decisions,
            capped: record.capped,
            bot_loops: record.bot_loops,
            error: record.engine_error.clone(),
            kept,
        }
    }

    pub fn sole_winner(&self) -> Option<usize> {
        let mut winners = self
            .placements
            .iter()
            .enumerate()
            .filter(|(_, p)| **p == 1)
            .map(|(s, _)| s);
        match (winners.next(), winners.next()) {
            (Some(w), None) => Some(w),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct StatsContext {
    pub deck_slugs: Vec<String>,
    pub run_name: String,
    pub server_url: String,
}

impl StatsContext {
    pub fn link(&self, game: u64) -> String {
        format!(
            "{}/replays?run={}&game={}",
            self.server_url.trim_end_matches('/'),
            self.run_name.replace('%', "%25").replace(' ', "%20"),
            game
        )
    }

    fn deck_slug(&self, deck: usize) -> String {
        self.deck_slugs
            .get(deck)
            .cloned()
            .unwrap_or_else(|| format!("deck{deck}"))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct GameSet {
    #[ts(type = "number")]
    pub count: u64,
    pub game_ranges: String,
    #[ts(type = "number | null")]
    pub first_kept_game: Option<u64>,
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct SubjectStats {
    pub label: String,
    pub deck: String,
    pub bot: String,
    #[ts(type = "number")]
    pub games: u64,
    #[ts(type = "number")]
    pub wins: u64,
    #[ts(type = "number")]
    pub draws: u64,
    #[ts(type = "number")]
    pub losses: u64,
    pub win_rate: f64,
    pub win_ci_low: f64,
    pub win_ci_high: f64,
    pub avg_placement: f64,
    #[ts(type = "Array<number>")]
    pub placement_counts: Vec<u64>,
    pub mean_mulligans: f64,
    pub keep_rate_on_7: f64,
    #[serde(flatten)]
    pub set: GameSet,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct MatchupRow {
    pub a: String,
    pub b: String,
    #[ts(type = "number")]
    pub games: u64,
    #[ts(type = "number")]
    pub a_wins: u64,
    #[ts(type = "number")]
    pub b_wins: u64,
    #[ts(type = "number")]
    pub ties: u64,
    pub a_win_rate: f64,
    pub a_ci_low: f64,
    pub a_ci_high: f64,
    #[serde(default)]
    pub mirror: bool,
    #[serde(default)]
    pub turns: Option<Distribution>,
    #[serde(flatten)]
    pub set: GameSet,
}

/// How each subject (row) does in the games where at least one other seat plays another subject
/// (column). `games[r][c]` counts the seats of `r` in such games, a game with two seats of `r`
/// counting twice. `wins[r][c]` counts those seats that won alone. The diagonal is the mirror: the
/// seats of `r` in games where another seat plays `r` too.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct Matrix {
    pub labels: Vec<String>,
    /// Empty in a summary saved before the matrix counted wins this way.
    #[serde(default)]
    #[ts(type = "Array<Array<number>>")]
    pub wins: Vec<Vec<u64>>,
    #[ts(type = "Array<Array<number>>")]
    pub games: Vec<Vec<u64>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct OrderRow {
    pub position: usize,
    pub label: String,
    #[ts(type = "number")]
    pub seats: u64,
    #[ts(type = "number")]
    pub wins: u64,
    pub win_rate: f64,
    pub win_ci_low: f64,
    pub win_ci_high: f64,
    #[serde(flatten)]
    pub set: GameSet,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct Distribution {
    pub mean: f64,
    pub median: f64,
    pub p90: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct LengthStats {
    pub turns: Distribution,
    pub decisions: Distribution,
    #[serde(flatten)]
    pub set: GameSet,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct MulliganStats {
    pub mean_per_seat: f64,
    pub keep_rate_on_7: f64,
    #[serde(flatten)]
    pub set: GameSet,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct Stats {
    #[ts(type = "number")]
    pub games: u64,
    pub players: usize,
    pub capped: GameSet,
    pub bot_loops: GameSet,
    pub errors: GameSet,
    pub decks: Vec<SubjectStats>,
    pub matchups: Vec<MatchupRow>,
    pub matrix: Option<Matrix>,
    pub turn_order: Vec<OrderRow>,
    pub length: LengthStats,
    pub mulligans: MulliganStats,
}

#[derive(Default)]
pub struct Collector {
    rows: Vec<GameRow>,
}

pub struct Finished {
    pub stats: Stats,
    pub rows: Vec<GameRow>,
}

#[derive(Default)]
struct SubjectAcc {
    games: Vec<u64>,
    wins: u64,
    draws: u64,
    placement_sum: u64,
    placement_counts: Vec<u64>,
    mulligan_sum: u64,
    seats: u64,
    kept_on_7: u64,
}

#[derive(Default)]
struct PairAcc {
    games: Vec<u64>,
    turns: Vec<f64>,
    a_wins: u64,
    b_wins: u64,
    ties: u64,
}

#[derive(Default)]
struct OrderAcc {
    games: Vec<u64>,
    seats: u64,
    wins: u64,
}

fn turn_order_slot(seat: usize, starting_player: usize, player_count: usize) -> usize {
    (seat + player_count - starting_player % player_count) % player_count
}

fn order_matchup_seats(
    left_seat: usize,
    left_subject: usize,
    right_seat: usize,
    right_subject: usize,
    starting_player: usize,
    player_count: usize,
) -> ((usize, usize), usize, usize) {
    match left_subject.cmp(&right_subject) {
        std::cmp::Ordering::Less => ((left_subject, right_subject), left_seat, right_seat),
        std::cmp::Ordering::Greater => ((right_subject, left_subject), right_seat, left_seat),
        std::cmp::Ordering::Equal => {
            let left_slot = turn_order_slot(left_seat, starting_player, player_count);
            let right_slot = turn_order_slot(right_seat, starting_player, player_count);
            let (first_to_play, second_to_play) = if left_slot <= right_slot {
                (left_seat, right_seat)
            } else {
                (right_seat, left_seat)
            };
            ((left_subject, right_subject), first_to_play, second_to_play)
        }
    }
}

impl Collector {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, record: &GameRecord, kept: bool) {
        self.rows.push(GameRow::from_record(record, kept));
    }

    pub fn add_row(&mut self, row: GameRow) {
        self.rows.push(row);
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn finish(mut self, ctx: &StatsContext) -> Finished {
        self.rows.sort_by_key(|r| r.game);
        let rows = self.rows;
        let kept_games: BTreeSet<u64> = rows.iter().filter(|r| r.kept).map(|r| r.game).collect();
        let set_of = |games: &[u64]| -> GameSet {
            let first_kept = games.iter().copied().find(|g| kept_games.contains(g));
            GameSet {
                count: games.len() as u64,
                game_ranges: format_ranges(games),
                first_kept_game: first_kept,
                link: first_kept.map(|g| ctx.link(g)),
            }
        };

        let players = rows.iter().map(|r| r.placements.len()).max().unwrap_or(0);
        let counted: Vec<&GameRow> = rows.iter().filter(|r| r.error.is_none()).collect();

        let subjects: Vec<(usize, String)> = counted
            .iter()
            .flat_map(|r| r.decks.iter().copied().zip(r.bots.iter().cloned()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let multi_bot = subjects.iter().map(|s| &s.1).collect::<BTreeSet<_>>().len() > 1;
        let index: BTreeMap<&(usize, String), usize> =
            subjects.iter().enumerate().map(|(i, s)| (s, i)).collect();
        let labels: Vec<String> = subjects
            .iter()
            .map(|(deck, bot)| {
                if multi_bot {
                    format!("{} ({bot})", ctx.deck_slug(*deck))
                } else {
                    ctx.deck_slug(*deck)
                }
            })
            .collect();

        let mut acc: Vec<SubjectAcc> = subjects.iter().map(|_| SubjectAcc::default()).collect();
        let mut pairs: BTreeMap<(usize, usize), PairAcc> = BTreeMap::new();
        let mut matrix_wins = vec![vec![0u64; subjects.len()]; subjects.len()];
        let mut matrix_games = vec![vec![0u64; subjects.len()]; subjects.len()];
        let mut order: Vec<OrderAcc> = (0..players).map(|_| OrderAcc::default()).collect();
        let mut turns: Vec<f64> = Vec::new();
        let mut decisions: Vec<f64> = Vec::new();
        let mut mulligan_sum = 0u64;
        let mut mulligan_seats = 0u64;
        let mut mulligan_kept_on_7 = 0u64;
        let mut capped_games = Vec::new();
        let mut bot_loop_games = Vec::new();
        let mut error_games = Vec::new();
        let mut counted_games = Vec::new();

        for r in &rows {
            if r.error.is_some() {
                error_games.push(r.game);
                continue;
            }
            if r.capped {
                capped_games.push(r.game);
            }
            if r.bot_loops > 0 {
                bot_loop_games.push(r.game);
            }
            counted_games.push(r.game);
            turns.push(f64::from(r.turns));
            decisions.push(f64::from(r.decisions));
            let n = r.placements.len();
            let winner = r.sole_winner();
            let seat_subjects: Vec<usize> = (0..n)
                .map(|s| index[&(r.decks[s], r.bots[s].clone())])
                .collect();

            for s in 0..n {
                let a = &mut acc[seat_subjects[s]];
                if a.games.last() != Some(&r.game) {
                    a.games.push(r.game);
                }
                let place = r.placements[s];
                if winner == Some(s) {
                    a.wins += 1;
                } else if place == 1 {
                    a.draws += 1;
                }
                a.placement_sum += u64::from(place);
                let slot = usize::from(place.max(1)) - 1;
                if a.placement_counts.len() <= slot {
                    a.placement_counts.resize(slot + 1, 0);
                }
                a.placement_counts[slot] += 1;
                a.mulligan_sum += u64::from(r.mulligans[s]);
                a.seats += 1;
                mulligan_sum += u64::from(r.mulligans[s]);
                mulligan_seats += 1;
                if r.mulligans[s] == 0 {
                    a.kept_on_7 += 1;
                    mulligan_kept_on_7 += 1;
                }

                let position = turn_order_slot(s, r.starting_player, n);
                let o = &mut order[position];
                if o.games.last() != Some(&r.game) {
                    o.games.push(r.game);
                }
                o.seats += 1;
                if winner == Some(s) {
                    o.wins += 1;
                }
            }

            for (seat, &row) in seat_subjects.iter().enumerate() {
                let opponents: BTreeSet<usize> = seat_subjects
                    .iter()
                    .enumerate()
                    .filter(|&(other, _)| other != seat)
                    .map(|(_, &subject)| subject)
                    .collect();
                for column in opponents {
                    matrix_games[row][column] += 1;
                    if winner == Some(seat) {
                        matrix_wins[row][column] += 1;
                    }
                }
            }

            for i in 0..n {
                for j in (i + 1)..n {
                    let ((lo, hi), a_seat, b_seat) = order_matchup_seats(
                        i,
                        seat_subjects[i],
                        j,
                        seat_subjects[j],
                        r.starting_player,
                        n,
                    );
                    let p = pairs.entry((lo, hi)).or_default();
                    if p.games.last() != Some(&r.game) {
                        p.games.push(r.game);
                        p.turns.push(f64::from(r.turns));
                    }
                    match r.placements[a_seat].cmp(&r.placements[b_seat]) {
                        std::cmp::Ordering::Less => p.a_wins += 1,
                        std::cmp::Ordering::Greater => p.b_wins += 1,
                        std::cmp::Ordering::Equal => p.ties += 1,
                    }
                }
            }
        }

        let decks: Vec<SubjectStats> = subjects
            .iter()
            .zip(&acc)
            .zip(&labels)
            .map(|(((deck, bot), a), label)| {
                let seats = a.seats;
                let (low, high) = wilson_interval(a.wins, seats);
                let mut counts = a.placement_counts.clone();
                counts.resize(players.max(counts.len()), 0);
                SubjectStats {
                    label: label.clone(),
                    deck: ctx.deck_slug(*deck),
                    bot: bot.clone(),
                    games: seats,
                    wins: a.wins,
                    draws: a.draws,
                    losses: seats - a.wins - a.draws,
                    win_rate: ratio(a.wins, seats),
                    win_ci_low: low,
                    win_ci_high: high,
                    avg_placement: ratio(a.placement_sum, seats),
                    placement_counts: counts,
                    mean_mulligans: ratio(a.mulligan_sum, seats),
                    keep_rate_on_7: ratio(a.kept_on_7, seats),
                    set: set_of(&a.games),
                }
            })
            .collect();

        let matchups: Vec<MatchupRow> = pairs
            .iter_mut()
            .map(|(&(x, y), p)| {
                let games = p.games.len() as u64;
                let total = p.a_wins + p.b_wins + p.ties;
                let (low, high) = wilson_interval(p.a_wins, total);
                MatchupRow {
                    a: labels[x].clone(),
                    b: labels[y].clone(),
                    games,
                    a_wins: p.a_wins,
                    b_wins: p.b_wins,
                    ties: p.ties,
                    a_win_rate: ratio(p.a_wins, total),
                    a_ci_low: low,
                    a_ci_high: high,
                    mirror: subjects[x].0 == subjects[y].0,
                    turns: Some(distribution(&mut p.turns)),
                    set: set_of(&p.games),
                }
            })
            .collect();

        let matrix = (players >= 2 && !subjects.is_empty()).then(|| Matrix {
            labels: labels.clone(),
            wins: matrix_wins,
            games: matrix_games,
        });

        let turn_order: Vec<OrderRow> = order
            .iter()
            .enumerate()
            .filter(|(_, o)| o.seats > 0)
            .map(|(i, o)| {
                let (low, high) = wilson_interval(o.wins, o.seats);
                let label = if players == 2 {
                    if i == 0 { "play" } else { "draw" }.to_string()
                } else {
                    format!("position {}", i + 1)
                };
                OrderRow {
                    position: i + 1,
                    label,
                    seats: o.seats,
                    wins: o.wins,
                    win_rate: ratio(o.wins, o.seats),
                    win_ci_low: low,
                    win_ci_high: high,
                    set: set_of(&o.games),
                }
            })
            .collect();

        let stats = Stats {
            games: rows.len() as u64,
            players,
            capped: set_of(&capped_games),
            bot_loops: set_of(&bot_loop_games),
            errors: set_of(&error_games),
            decks,
            matchups,
            matrix,
            turn_order,
            length: LengthStats {
                turns: distribution(&mut turns),
                decisions: distribution(&mut decisions),
                set: set_of(&counted_games),
            },
            mulligans: MulliganStats {
                mean_per_seat: ratio(mulligan_sum, mulligan_seats),
                keep_rate_on_7: ratio(mulligan_kept_on_7, mulligan_seats),
                set: set_of(&counted_games),
            },
        };
        Finished { stats, rows }
    }
}

fn ratio(num: u64, den: u64) -> f64 {
    if den == 0 {
        0.0
    } else {
        num as f64 / den as f64
    }
}

fn distribution(values: &mut [f64]) -> Distribution {
    if values.is_empty() {
        return Distribution {
            mean: 0.0,
            median: 0.0,
            p90: 0.0,
        };
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let n = values.len();
    let median = if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    };
    let rank = ((0.9 * n as f64).ceil() as usize).clamp(1, n);
    Distribution {
        mean: values.iter().sum::<f64>() / n as f64,
        median,
        p90: values[rank - 1],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::calculate_placements;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-3, "{a} vs {b}");
    }

    #[test]
    fn wilson_matches_known_values() {
        let (lo, hi) = wilson_interval(5, 10);
        close(lo, 0.2366);
        close(hi, 0.7634);
        let (lo, hi) = wilson_interval(0, 10);
        close(lo, 0.0);
        close(hi, 0.2775);
        let (lo, hi) = wilson_interval(10, 10);
        close(lo, 0.7225);
        close(hi, 1.0);
        let (lo, hi) = wilson_interval(50, 100);
        close(lo, 0.4038);
        close(hi, 0.5962);
        assert_eq!(wilson_interval(0, 0), (0.0, 0.0));
    }

    #[test]
    fn ranges_are_compact() {
        assert_eq!(format_ranges(&[]), "");
        assert_eq!(format_ranges(&[4]), "4");
        assert_eq!(format_ranges(&[3, 4]), "3-4");
        let mut games: Vec<u64> = (0..100).collect();
        games.push(205);
        assert_eq!(format_ranges(&games), "0-99,205");
        assert_eq!(format_ranges(&[1, 3, 5, 6, 7, 9]), "1,3,5-7,9");
    }

    fn game(n: u64, decks: &[usize], placements: &[u8], start: usize, kept: bool) -> GameRow {
        GameRow {
            game: n,
            seed: n,
            decks: decks.to_vec(),
            bots: vec!["heuristic".into(); decks.len()],
            placements: placements.to_vec(),
            mulligans: vec![0; decks.len()],
            starting_player: start,
            turns: 10,
            decisions: 100,
            capped: false,
            bot_loops: 0,
            error: None,
            kept,
        }
    }

    fn ctx() -> StatsContext {
        StatsContext {
            deck_slugs: vec!["red".into(), "green".into(), "blue".into()],
            run_name: "demo".into(),
            server_url: "http://127.0.0.1:7878/".into(),
        }
    }

    #[test]
    fn two_seat_stats_split_play_and_draw() {
        let mut c = Collector::new();
        for g in 0..3 {
            c.add_row(game(g, &[0, 1], &[1, 2], 0, g >= 1));
        }
        c.add_row(game(3, &[0, 1], &[2, 1], 1, true));
        c.add_row(game(4, &[0, 1], &[1, 1], 0, false));
        let done = c.finish(&ctx());
        let s = &done.stats;
        assert_eq!(s.games, 5);
        let red = &s.decks[0];
        assert_eq!((red.wins, red.draws, red.losses, red.games), (3, 1, 1, 5));
        assert_eq!(red.set.game_ranges, "0-4");
        assert_eq!(red.set.first_kept_game, Some(1));
        assert_eq!(
            red.set.link.as_deref(),
            Some("http://127.0.0.1:7878/replays?run=demo&game=1")
        );
        close(red.win_rate, 0.6);
        assert_eq!(red.placement_counts, vec![4, 1]);
        close(red.avg_placement, 1.2);
        assert_eq!(s.matchups.len(), 1);
        let m = &s.matchups[0];
        assert_eq!((m.a_wins, m.b_wins, m.ties, m.games), (3, 1, 1, 5));
        let play = &s.turn_order[0];
        assert_eq!(play.label, "play");
        assert_eq!((play.seats, play.wins), (5, 4));
        let draw = &s.turn_order[1];
        assert_eq!(draw.label, "draw");
        assert_eq!((draw.seats, draw.wins), (5, 0));
        assert_eq!(
            s.matrix.as_ref().expect("matrix for 2 seats").games[0][1],
            5
        );
    }

    #[test]
    fn a_deck_in_two_seats_makes_a_mirror_row_with_its_turns() {
        let mut c = Collector::new();
        let mut g0 = game(0, &[0, 0, 1], &[1, 3, 2], 0, true);
        g0.turns = 8;
        let mut g1 = game(1, &[0, 0, 1], &[2, 2, 1], 0, true);
        g1.turns = 12;
        let mut g2 = game(2, &[0, 0], &[2, 1], 1, true);
        g2.turns = 13;
        for g in [g0, g1, g2] {
            c.add_row(g);
        }
        let s = c.finish(&ctx()).stats;

        let red = &s.decks[0];
        assert_eq!((red.games, red.wins), (6, 2));
        close(red.win_rate, 1.0 / 3.0);

        assert_eq!(s.matchups.len(), 2);
        let mirror = &s.matchups[0];
        assert_eq!((mirror.a.as_str(), mirror.b.as_str()), ("red", "red"));
        assert!(mirror.mirror);
        assert_eq!(mirror.games, 3);
        assert_eq!((mirror.a_wins, mirror.b_wins, mirror.ties), (2, 0, 1));
        close(mirror.a_win_rate, 2.0 / 3.0);
        let mirror_turns = mirror.turns.as_ref().expect("mirror turns");
        close(mirror_turns.mean, 11.0);
        close(mirror_turns.median, 12.0);
        assert_eq!(mirror.set.game_ranges, "0-2");

        let red_green = &s.matchups[1];
        assert!(!red_green.mirror);
        assert_eq!(
            (red_green.a_wins, red_green.b_wins, red_green.ties),
            (1, 3, 0)
        );
        close(red_green.turns.as_ref().expect("matchup turns").mean, 10.0);
        assert_eq!(red_green.set.game_ranges, "0-1");
    }

    #[test]
    fn missing_matchup_turns_deserializes_as_none_while_zero_turns_stays_some() {
        let legacy: MatchupRow = serde_json::from_str(
            r#"{
                "a": "red",
                "b": "green",
                "games": 1,
                "a_wins": 1,
                "b_wins": 0,
                "ties": 0,
                "a_win_rate": 1.0,
                "a_ci_low": 0.2,
                "a_ci_high": 1.0,
                "count": 1,
                "game_ranges": "0"
            }"#,
        )
        .expect("legacy matchup row");
        assert_eq!(legacy.turns, None);

        let zero_turns: MatchupRow = serde_json::from_str(
            r#"{
                "a": "red",
                "b": "green",
                "games": 1,
                "a_wins": 1,
                "b_wins": 0,
                "ties": 0,
                "a_win_rate": 1.0,
                "a_ci_low": 0.2,
                "a_ci_high": 1.0,
                "turns": { "mean": 0.0, "median": 0.0, "p90": 0.0 },
                "count": 1,
                "game_ranges": "0"
            }"#,
        )
        .expect("zero turns matchup row");
        assert_eq!(zero_turns.turns, Some(Distribution::default()));
    }

    #[test]
    fn placement_ties_come_from_elimination_order() {
        assert_eq!(calculate_placements(3, &[0, 1], &[vec![2]]), vec![1, 1, 3]);
        assert_eq!(
            calculate_placements(3, &[], &[vec![0, 1, 2]]),
            vec![1, 1, 1]
        );
        let mut c = Collector::new();
        c.add_row(game(0, &[0, 1, 2], &[1, 1, 3], 0, false));
        let s = c.finish(&ctx()).stats;
        for d in &s.decks[..2] {
            assert_eq!((d.wins, d.draws, d.losses), (0, 1, 0));
        }
        assert_eq!(s.decks[2].losses, 1);
        let red_green = &s.matchups[0];
        assert_eq!(
            (red_green.a_wins, red_green.b_wins, red_green.ties),
            (0, 0, 1)
        );
    }

    #[test]
    fn three_seat_run_has_positions_and_a_matrix() {
        let mut c = Collector::new();
        let decks = [[0, 1, 2], [1, 2, 0], [2, 0, 1]];
        let mut n = 0;
        for _ in 0..4 {
            for d in decks {
                c.add_row(game(n, &d, &[1, 2, 3], 0, n % 2 == 0));
                n += 1;
            }
        }
        let s = c.finish(&ctx()).stats;
        assert_eq!(s.players, 3);
        assert_eq!(s.turn_order.len(), 3);
        assert_eq!(s.turn_order[0].label, "position 1");
        assert_eq!((s.turn_order[0].seats, s.turn_order[0].wins), (12, 12));
        assert_eq!(s.turn_order[2].wins, 0);
        for d in &s.decks {
            assert_eq!(d.games, 12);
            assert_eq!(d.wins, 4);
            assert_eq!(d.placement_counts, vec![4, 4, 4]);
            close(d.avg_placement, 2.0);
        }
        assert_eq!(s.matchups.len(), 3);
        let matrix = s.matrix.as_ref().expect("matrix for 3 decks");
        assert_eq!(matrix.labels, vec!["red", "green", "blue"]);
        for row in 0..3 {
            for column in 0..3 {
                let expected = if row == column { (0, 0) } else { (4, 12) };
                assert_eq!(
                    (matrix.wins[row][column], matrix.games[row][column]),
                    expected
                );
            }
        }
        let rg = &s.matchups[0];
        assert_eq!(
            (rg.a.as_str(), rg.b.as_str(), rg.games),
            ("red", "green", 12)
        );
        assert_eq!(rg.a_wins + rg.b_wins, 12);
        assert_eq!(rg.set.game_ranges, "0-11");
        assert_eq!(rg.set.first_kept_game, Some(0));
    }

    #[test]
    fn the_matrix_counts_wins_in_games_with_the_column_deck_as_an_opponent() {
        let mut c = Collector::new();
        // Red wins alone with a second red seat and a green seat.
        c.add_row(game(0, &[0, 0, 1], &[1, 2, 3], 0, false));
        // Green wins alone against red and blue.
        c.add_row(game(1, &[0, 1, 2], &[2, 1, 3], 0, false));
        // Red and green share first place: nobody wins.
        c.add_row(game(2, &[0, 1, 2], &[1, 1, 3], 0, false));
        let s = c.finish(&ctx()).stats;
        let m = s.matrix.expect("matrix");
        assert_eq!(m.labels, vec!["red", "green", "blue"]);
        // Each red seat of the first game counts once for the red mirror and once against green.
        assert_eq!(m.games[0], vec![2, 4, 2]);
        assert_eq!(m.wins[0], vec![1, 1, 0]);
        assert_eq!(m.games[1], vec![3, 0, 2]);
        assert_eq!(m.wins[1], vec![1, 0, 1]);
        assert_eq!(m.games[2], vec![2, 2, 0]);
        assert_eq!(m.wins[2], vec![0, 0, 0]);
    }

    #[test]
    fn the_matrix_of_two_seats_is_the_head_to_head_record() {
        let mut c = Collector::new();
        for g in 0..3 {
            c.add_row(game(g, &[0, 1], &[1, 2], 0, false));
        }
        c.add_row(game(3, &[1, 0], &[1, 2], 0, false));
        c.add_row(game(4, &[0, 1], &[1, 1], 0, false));
        let s = c.finish(&ctx()).stats;
        let m = s.matrix.expect("matrix for 2 seats");
        let pair = &s.matchups[0];
        assert_eq!((pair.a.as_str(), pair.b.as_str()), ("red", "green"));
        assert_eq!(
            (m.wins[0][1], m.games[0][1]),
            (pair.a_wins, pair.a_wins + pair.b_wins + pair.ties)
        );
        assert_eq!((m.wins[1][0], m.games[1][0]), (pair.b_wins, 5));
        assert_eq!((m.wins[0][1], m.games[0][1]), (3, 5));
    }

    #[test]
    fn the_matrix_counts_every_seat_of_a_mirror_and_leaves_unmet_decks_empty() {
        let mut c = Collector::new();
        c.add_row(game(0, &[0, 1], &[1, 2], 0, false));
        c.add_row(game(1, &[2, 2], &[1, 2], 0, false));
        c.add_row(game(2, &[2, 2], &[2, 1], 0, false));
        let s = c.finish(&ctx()).stats;
        let m = s.matrix.expect("matrix");
        // Both seats of a mirror game count, and one of them won alone.
        assert_eq!((m.wins[2][2], m.games[2][2]), (2, 4));
        assert_eq!((m.wins[0][2], m.games[0][2]), (0, 0));
        assert_eq!((m.wins[2][0], m.games[2][0]), (0, 0));
        assert_eq!((m.wins[0][0], m.games[0][0]), (0, 0));
    }

    #[test]
    fn a_summary_saved_before_the_matrix_counted_wins_still_loads() {
        let old: Matrix = serde_json::from_str(
            r#"{"labels":["red","green","blue"],"win_rates":[[null,0.5,0.5],[0.5,null,0.5],[0.5,0.5,null]],"games":[[0,4,4],[4,0,4],[4,4,0]]}"#,
        )
        .expect("old matrix");
        assert!(old.wins.is_empty());
        assert_eq!(old.games[0], vec![0, 4, 4]);
    }

    #[test]
    fn errors_are_left_out_and_listed() {
        let mut c = Collector::new();
        c.add_row(game(0, &[0, 1], &[1, 2], 0, true));
        let mut bad = game(1, &[0, 1], &[1, 1], 0, true);
        bad.error = Some("no resolver".to_string());
        c.add_row(bad);
        let mut capped = game(2, &[0, 1], &[1, 1], 0, false);
        capped.capped = true;
        c.add_row(capped);
        let s = c.finish(&ctx()).stats;
        assert_eq!(s.games, 3);
        assert_eq!(s.errors.game_ranges, "1");
        assert_eq!(
            s.errors.link.as_deref().map(|l| l.ends_with("game=1")),
            Some(true)
        );
        assert_eq!(s.capped.game_ranges, "2");
        assert_eq!(s.length.set.game_ranges, "0,2");
        assert_eq!(s.decks[0].games, 2);
    }

    #[test]
    fn length_and_mulligan_summaries() {
        let mut c = Collector::new();
        for (g, turns) in [3u32, 5, 7, 9, 11, 13, 15, 17, 19, 21]
            .into_iter()
            .enumerate()
        {
            let mut row = game(g as u64, &[0, 1], &[1, 2], 0, false);
            row.turns = turns;
            row.mulligans = vec![u32::from(g % 5 == 0), 0];
            c.add_row(row);
        }
        let s = c.finish(&ctx()).stats;
        close(s.length.turns.mean, 12.0);
        close(s.length.turns.median, 12.0);
        close(s.length.turns.p90, 19.0);
        close(s.mulligans.mean_per_seat, 0.1);
        close(s.mulligans.keep_rate_on_7, 0.9);
    }
}

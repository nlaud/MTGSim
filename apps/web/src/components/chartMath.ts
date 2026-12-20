import type { MatchupRow } from '../generated/MatchupRow';
import type { Matrix } from '../generated/Matrix';
import type { SubjectStats } from '../generated/SubjectStats';
import { formatPercent } from './runFormat';

const Z95 = 1.959963984540054;

export interface Interval {
  low: number;
  high: number;
}

/** The 95% Wilson interval of a share, as the simulator computes it. */
export function wilsonInterval(successes: number, total: number): Interval {
  if (total === 0) return { low: 0, high: 0 };
  const p = successes / total;
  const z2 = Z95 * Z95;
  const denominator = 1 + z2 / total;
  const centre = (p + z2 / (2 * total)) / denominator;
  const half = (Z95 * Math.sqrt((p * (1 - p)) / total + z2 / (4 * total * total))) / denominator;
  return { low: Math.max(0, centre - half), high: Math.min(1, centre + half) };
}

/** "± 4.1%": the wider half of the interval around the rate. */
export function plusMinus(rate: number, { low, high }: Interval): string {
  return `± ${formatPercent(Math.max(rate - low, high - rate))}`;
}

export function intervalText({ low, high }: Interval): string {
  return `95% interval ${formatPercent(low)} - ${formatPercent(high)}`;
}

export interface PlaceStat extends Interval {
  count: number;
  rate: number;
}

/**
 * How often a subject finished in a place (0 is first). A first place counts the sole wins,
 * with the interval the simulator computed. Draws are counted apart.
 */
export function placeStat(subject: SubjectStats, place: number): PlaceStat {
  if (place === 0) {
    return {
      count: subject.wins,
      rate: subject.win_rate,
      low: subject.win_ci_low,
      high: subject.win_ci_high,
    };
  }
  const count = subject.placement_counts[place] ?? 0;
  const rate = subject.games > 0 ? count / subject.games : 0;
  return { count, rate, ...wilsonInterval(count, subject.games) };
}

export interface PlacementInterval extends Interval {
  mean: number;
}

/**
 * The average place of a subject with its 95% interval: the mean of the places, plus or minus
 * 1.96 standard errors, kept between 1st and the last place. `counts[i]` is the number of games
 * in place i + 1.
 */
export function placementInterval(counts: readonly number[], games: number): PlacementInterval {
  const last = Math.max(1, counts.length);
  if (games <= 0) return { mean: 1, low: 1, high: 1 };
  const mean = counts.reduce((sum, count, i) => sum + count * (i + 1), 0) / games;
  const squares = counts.reduce((sum, count, i) => sum + count * (i + 1 - mean) ** 2, 0);
  const sd = games > 1 ? Math.sqrt(squares / (games - 1)) : 0;
  const half = (Z95 * sd) / Math.sqrt(games);
  return {
    mean,
    low: Math.max(1, mean - half),
    high: Math.min(last, mean + half),
  };
}

export interface Slice {
  index: number;
  fraction: number;
  path: string;
}

function hundredths(value: number): string {
  return (Math.round(value * 100) / 100 || 0).toString();
}

function point(radius: number, angle: number): string {
  return `${hundredths(radius * Math.sin(angle))} ${hundredths(-radius * Math.cos(angle))}`;
}

/** The slices of a pie around (0, 0), clockwise from the top. A value of 0 has no slice. */
export function pieSlices(values: readonly number[], radius: number): Slice[] {
  const total = values.reduce((sum, v) => sum + v, 0);
  if (total <= 0) return [];
  const slices: Slice[] = [];
  let start = 0;
  values.forEach((value, index) => {
    if (value <= 0) return;
    const fraction = value / total;
    const end = start + fraction * 2 * Math.PI;
    const r = radius.toString();
    const large = fraction > 0.5 ? '1' : '0';
    const path =
      fraction >= 1
        ? `M 0 -${r} A ${r} ${r} 0 1 1 0 ${r} A ${r} ${r} 0 1 1 0 -${r} Z`
        : `M 0 0 L ${point(radius, start)} A ${r} ${r} 0 ${large} 1 ${point(radius, end)} Z`;
    slices.push({ index, fraction, path });
    start = end;
  });
  return slices;
}

/** The share of each value in their sum, 0 for all of them when the sum is 0. */
export function shares(values: readonly number[]): number[] {
  const total = values.reduce((sum, v) => sum + v, 0);
  return values.map((v) => (total > 0 ? v / total : 0));
}

type Rgb = readonly [number, number, number];

const NEUTRAL: Rgb = [0x2b, 0x33, 0x3d];
const LOSING: Rgb = [0xa8, 0x38, 0x2f];
const WINNING: Rgb = [0x25, 0x78, 0x4a];

function mix(from: Rgb, to: Rgb, amount: number): string {
  const channel = (i: 0 | 1 | 2) => Math.round(from[i] + (to[i] - from[i]) * amount);
  return `rgb(${channel(0).toString()} ${channel(1).toString()} ${channel(2).toString()})`;
}

/**
 * A red to green background for a win rate: neutral at the fair share of a seat (1 / seats),
 * full red at half of it and full green at one and a half times it.
 */
export function heatColor(rate: number, seats: number): string {
  const fair = 1 / Math.max(2, seats);
  const amount = Math.min(1, Math.abs(rate - fair) / (fair / 2));
  return mix(NEUTRAL, rate < fair ? LOSING : WINNING, amount);
}

export interface Tile {
  wins: number;
  games: number;
}

/**
 * The win rate of the row deck in the games where the column deck is an opponent, or null when
 * they never met.
 */
export function tileOf(matrix: Matrix, row: string, column: string): Tile | null {
  const r = matrix.labels.indexOf(row);
  const c = matrix.labels.indexOf(column);
  const games = matrix.games[r]?.[c] ?? 0;
  return games > 0 ? { wins: matrix.wins[r]?.[c] ?? 0, games } : null;
}

/**
 * The record of the row deck against the column deck in the pairs of seats, as a run saved before
 * the matrix counted by games kept it. Null when they never met.
 */
export function pairTileOf(
  matchups: readonly MatchupRow[],
  row: string,
  column: string,
): Tile | null {
  for (const m of matchups) {
    const total = m.a_wins + m.b_wins + m.ties;
    if (total === 0) continue;
    if (m.a === row && m.b === column) return { wins: m.a_wins, games: total };
    if (m.a === column && m.b === row) return { wins: m.b_wins, games: total };
  }
  return null;
}

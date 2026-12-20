import { describe, expect, it } from 'vitest';
import type { MatchupRow } from '../generated/MatchupRow';
import type { Matrix } from '../generated/Matrix';
import type { SubjectStats } from '../generated/SubjectStats';
import {
  heatColor,
  pieSlices,
  placeStat,
  pairTileOf,
  placementInterval,
  plusMinus,
  shares,
  tileOf,
  wilsonInterval,
} from './chartMath';

function subject(patch: Partial<SubjectStats>): SubjectStats {
  return {
    label: 'red',
    deck: 'red',
    bot: 'heuristic',
    games: 30,
    wins: 12,
    draws: 2,
    losses: 16,
    win_rate: 0.4,
    win_ci_low: 0.25,
    win_ci_high: 0.58,
    avg_placement: 1.87,
    placement_counts: [14, 10, 6],
    mean_mulligans: 0.25,
    keep_rate_on_7: 0.8,
    count: 30,
    game_ranges: '0-29',
    first_kept_game: 0,
    link: null,
    ...patch,
  };
}

describe('wilsonInterval', () => {
  it('matches the interval of the simulator', () => {
    const { low, high } = wilsonInterval(16, 30);
    expect(low).toBeCloseTo(0.3614, 3);
    expect(high).toBeCloseTo(0.6977, 3);
  });

  it('stays inside 0 and 1 and is empty without games', () => {
    expect(wilsonInterval(0, 10).low).toBe(0);
    expect(wilsonInterval(10, 10).high).toBeCloseTo(1, 10);
    expect(wilsonInterval(0, 0)).toEqual({ low: 0, high: 0 });
  });
});

describe('plusMinus', () => {
  it('shows the wider half of the interval', () => {
    expect(plusMinus(0.4, { low: 0.3, high: 0.55 })).toBe('± 15.0%');
    expect(plusMinus(0.4, { low: 0.25, high: 0.45 })).toBe('± 15.0%');
    expect(plusMinus(0.5, { low: 0.4, high: 0.6 })).toBe('± 10.0%');
  });
});

describe('placeStat', () => {
  it('counts the sole wins of a first place, with the interval of the simulator', () => {
    expect(placeStat(subject({}), 0)).toEqual({ count: 12, rate: 0.4, low: 0.25, high: 0.58 });
  });

  it('counts the finishes of a later place and computes their interval', () => {
    const second = placeStat(subject({}), 1);
    expect(second.count).toBe(10);
    expect(second.rate).toBeCloseTo(1 / 3);
    expect(second.low).toBeLessThan(second.rate);
    expect(second.high).toBeGreaterThan(second.rate);
    expect(placeStat(subject({ placement_counts: [14] }), 2).count).toBe(0);
  });
});

describe('placementInterval', () => {
  it('is the mean place plus or minus 1.96 standard errors', () => {
    const { mean, low, high } = placementInterval([14, 10, 6], 30);
    expect(mean).toBeCloseTo(52 / 30, 10);
    expect(low).toBeCloseTo(1.4524, 3);
    expect(high).toBeCloseTo(2.0142, 3);
  });

  it('has no spread for one game', () => {
    expect(placementInterval([0, 1, 0], 1)).toEqual({ mean: 2, low: 2, high: 2 });
  });

  it('has no spread when every game ends in the same place', () => {
    expect(placementInterval([0, 0, 30], 30)).toEqual({ mean: 3, low: 3, high: 3 });
  });

  it('stays between 1st and the last place', () => {
    expect(placementInterval([29, 0, 1], 30).low).toBe(1);
    expect(placementInterval([1, 0, 29], 30).high).toBe(3);
  });

  it('is 1st place without games', () => {
    expect(placementInterval([0, 0], 0)).toEqual({ mean: 1, low: 1, high: 1 });
  });
});

describe('pieSlices', () => {
  it('sizes each slice by its share and skips empty ones', () => {
    const slices = pieSlices([1, 0, 3], 100);
    expect(slices.map((s) => [s.index, s.fraction])).toEqual([
      [0, 0.25],
      [2, 0.75],
    ]);
    expect(slices[0]?.path).toBe('M 0 0 L 0 -100 A 100 100 0 0 1 100 0 Z');
    expect(slices[1]?.path).toContain('A 100 100 0 1 1');
  });

  it('draws one slice as a full circle and nothing for no games', () => {
    const [only] = pieSlices([0, 5], 10);
    expect(only?.fraction).toBe(1);
    expect(only?.path).toContain('A 10 10 0 1 1 0 10');
    expect(pieSlices([0, 0], 10)).toEqual([]);
  });
});

describe('shares', () => {
  it('divides by the sum', () => {
    expect(shares([1, 3])).toEqual([0.25, 0.75]);
    expect(shares([0, 0])).toEqual([0, 0]);
  });
});

describe('heatColor', () => {
  it('is neutral at the fair share and turns red below and green above, at 2 seats', () => {
    expect(heatColor(0.5, 2)).toBe('rgb(43 51 61)');
    expect(heatColor(0, 2)).toBe('rgb(168 56 47)');
    expect(heatColor(1, 2)).toBe('rgb(37 120 74)');
    expect(heatColor(0.25, 2)).toBe(heatColor(0, 2));
    expect(heatColor(0.375, 2)).toBe('rgb(106 54 54)');
  });

  it('is neutral at a third with 3 seats, full red at a sixth and full green at a half', () => {
    expect(heatColor(1 / 3, 3)).toBe('rgb(43 51 61)');
    expect(heatColor(1 / 6, 3)).toBe(heatColor(0, 2));
    expect(heatColor(0.05, 3)).toBe(heatColor(0, 2));
    expect(heatColor(0.5, 3)).toBe(heatColor(1, 2));
    expect(heatColor(0.9, 3)).toBe(heatColor(1, 2));
  });
});

describe('tileOf', () => {
  const matrix: Matrix = {
    labels: ['red', 'green', 'blue'],
    wins: [
      [1, 6, 0],
      [3, 0, 0],
      [0, 0, 0],
    ],
    games: [
      [2, 12, 0],
      [9, 0, 0],
      [0, 0, 0],
    ],
  };

  it('reads the wins of the row deck in the games with the column deck as an opponent', () => {
    expect(tileOf(matrix, 'red', 'green')).toEqual({ wins: 6, games: 12 });
    expect(tileOf(matrix, 'green', 'red')).toEqual({ wins: 3, games: 9 });
    expect(tileOf(matrix, 'red', 'red')).toEqual({ wins: 1, games: 2 });
  });

  it('is empty for decks that never met', () => {
    expect(tileOf(matrix, 'red', 'blue')).toBeNull();
    expect(tileOf(matrix, 'green', 'green')).toBeNull();
  });
});

describe('pairTileOf', () => {
  const row = (a: string, b: string, aWins: number, bWins: number, ties: number): MatchupRow => ({
    a,
    b,
    games: aWins + bWins + ties,
    a_wins: aWins,
    b_wins: bWins,
    ties,
    a_win_rate: 0,
    a_ci_low: 0,
    a_ci_high: 0,
    mirror: false,
    turns: null,
    count: 0,
    game_ranges: '',
    first_kept_game: null,
    link: null,
  });
  const matchups = [row('red', 'green', 7, 3, 2)];

  it('reads the record of the pairs of seats from the side of the row deck', () => {
    expect(pairTileOf(matchups, 'red', 'green')).toEqual({ wins: 7, games: 12 });
    expect(pairTileOf(matchups, 'green', 'red')).toEqual({ wins: 3, games: 12 });
  });

  it('is empty for decks that never met', () => {
    expect(pairTileOf(matchups, 'red', 'blue')).toBeNull();
  });
});

import { fireEvent, render, screen, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { GameSet } from '../generated/GameSet';
import type { MatchupRow } from '../generated/MatchupRow';
import type { RunReport } from '../generated/RunReport';
import type { SubjectStats } from '../generated/SubjectStats';
import { RunStats } from './RunStats';

const set = (count: number): GameSet => ({
  count,
  game_ranges: count > 0 ? `0-${(count - 1).toString()}` : '',
  first_kept_game: count > 0 ? 0 : null,
  link: null,
});

function subject(deck: string, wins: number, places: number[], avg: number): SubjectStats {
  return {
    label: deck,
    deck,
    bot: 'heuristic',
    games: 30,
    wins,
    draws: 0,
    losses: 30 - wins,
    win_rate: wins / 30,
    win_ci_low: Math.max(0, wins / 30 - 0.1),
    win_ci_high: Math.min(1, wins / 30 + 0.1),
    avg_placement: avg,
    placement_counts: places,
    mean_mulligans: 0.25,
    keep_rate_on_7: 0.8,
    ...set(30),
  };
}

function matchup(a: string, b: string, aWins: number, bWins: number, ties: number): MatchupRow {
  const total = aWins + bWins + ties;
  return {
    a,
    b,
    games: total,
    a_wins: aWins,
    b_wins: bWins,
    ties,
    a_win_rate: aWins / total,
    a_ci_low: 0,
    a_ci_high: 1,
    mirror: false,
    turns: { mean: 11.2, median: 11, p90: 14 },
    ...set(total),
  };
}

const MATRIX = {
  labels: ['red', 'green', 'blue'],
  wins: [
    [3, 18, 12],
    [10, 0, 9],
    [4, 8, 0],
  ],
  games: [
    [6, 30, 30],
    [30, 0, 30],
    [30, 30, 0],
  ],
};

/** A run saved before the matrix counted wins by games. */
function legacyReport(): RunReport {
  const saved = report(false);
  return { ...saved, stats: { ...saved.stats, matrix: { ...MATRIX, wins: [] } } };
}

function report(stopped: boolean): RunReport {
  return {
    run: {
      engine_version: '0.1.0',
      format: 'freeform',
      players: 3,
      games: stopped ? 1000 : 30,
      stopped,
      seed: 7,
      max_turns: 60,
      max_decisions: 20000,
      keep: 'all',
      kept_games: 30,
      decks: ['red', 'green', 'blue'],
      deck_names: ['Red Deck', 'Green Deck', 'Blue Deck'],
      deck_colors: [
        { white: 0, blue: 0, black: 0, red: 12, green: 0, colorless: 0 },
        { white: 0, blue: 0, black: 0, red: 0, green: 9, colorless: 0 },
        { white: 0, blue: 10, black: 0, red: 0, green: 0, colorless: 0 },
      ],
      bots: ['heuristic'],
    },
    timing: { seconds: 2, games_per_second: 15, threads: 4 },
    stats: {
      games: 30,
      players: 3,
      capped: set(2),
      bot_loops: set(0),
      errors: set(0),
      decks: [
        subject('red', 12, [12, 10, 8], 1.87),
        subject('green', 10, [10, 11, 9], 1.97),
        subject('blue', 8, [8, 9, 13], 2.17),
      ],
      matchups: [
        matchup('red', 'green', 18, 10, 2),
        matchup('red', 'blue', 20, 10, 0),
        matchup('green', 'blue', 16, 14, 0),
        { ...matchup('red', 'red', 9, 9, 1), mirror: true },
      ],
      matrix: MATRIX,
      turn_order: [1, 2, 3].map((position) => ({
        position,
        label: `position ${position.toString()}`,
        seats: 30,
        wins: 10,
        win_rate: 1 / 3,
        win_ci_low: 0.2,
        win_ci_high: 0.5,
        ...set(30),
      })),
      length: {
        turns: { mean: 11.4, median: 11, p90: 15 },
        decisions: { mean: 312.6, median: 300, p90: 420 },
        ...set(30),
      },
      mulligans: { mean_per_seat: 0.25, keep_rate_on_7: 0.8, ...set(30) },
    },
  };
}

describe('RunStats', () => {
  it('shows the figures without a line under them', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const figures = document.querySelector('.figures');
    expect(figures?.textContent).toBe(
      'Games30Turns11.4Decisions313Mulligans0.25Capped2Engine errors0',
    );
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('lists the decks by win rate with the half width of their interval', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const keys = within(screen.getByRole('region', { name: 'Win rates' })).getAllByRole('button');
    expect(keys.map((k) => k.textContent)).toEqual([
      'Red Deck40.0%± 10.0%1.87 ± 0.29',
      'Green Deck33.3%± 10.0%1.97 ± 0.29',
      'Blue Deck26.7%± 10.0%2.17 ± 0.30',
    ]);
    expect(keys[0]).toHaveAttribute('title', expect.stringContaining('30 games'));
    expect(keys[0]).toHaveAttribute('title', expect.stringContaining('0.25 mulligans'));
    expect(keys[0]).toHaveAttribute('title', expect.not.stringContaining('average place'));
  });

  it('draws the average place of each deck as an error bar on one axis', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const wins = screen.getByRole('region', { name: 'Win rates' });
    const [red, , blue] = within(wins).getAllByRole('button');
    const bar = (key: HTMLElement | undefined) => {
      const whisker = key?.querySelector<HTMLElement>('.place-whisker');
      const dot = key?.querySelector<HTMLElement>('.place-dot');
      return [whisker?.style.left, whisker?.style.right, dot?.style.left];
    };
    // 3 places: the axis runs from 1st at 0% to 3rd at 100%.
    expect(parseFloat(bar(red)[0] ?? '')).toBeLessThan(parseFloat(bar(red)[2] ?? ''));
    expect(parseFloat(bar(red)[2] ?? '')).toBeCloseTo(43.33, 1);
    expect(parseFloat(bar(blue)[2] ?? '')).toBeCloseTo(58.33, 1);
    expect(wins.querySelector('.key-head')).toHaveTextContent('Win rateAverage place');
    expect(wins.querySelector('.key-axis')).toHaveTextContent('1st3rd');
  });

  it('counts a later place when it is chosen', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const wins = screen.getByRole('region', { name: 'Win rates' });
    expect(
      within(wins)
        .getAllByRole('option')
        .map((o) => o.textContent),
    ).toEqual(['1st place', '2nd place', '3rd place']);
    fireEvent.change(within(wins).getByRole('combobox', { name: 'Place' }), {
      target: { value: '1' },
    });
    const keys = within(wins).getAllByRole('button');
    expect(
      keys.map((k) => [
        k.querySelector('.key-name')?.textContent,
        k.querySelector('.key-rate')?.textContent,
      ]),
    ).toEqual([
      ['Green Deck', '36.7%'],
      ['Red Deck', '33.3%'],
      ['Blue Deck', '30.0%'],
    ]);
    expect(keys[0]?.querySelector('.key-interval')?.textContent).toMatch(/^± \d+\.\d%$/);
    expect(within(wins).getByText('2nd place', { selector: '.key-head-rate' })).toBeInTheDocument();
    expect(keys[0]?.querySelector('.place-value')?.textContent).toBe('1.97 ± 0.29');
  });

  it('gives each deck its own color, in the key and the matrix', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const swatches = within(screen.getByRole('region', { name: 'Win rates' }))
      .getAllByRole('button')
      .map((k) => k.querySelector<HTMLElement>('.swatch')?.style.background);
    expect(new Set(swatches).size).toBe(3);
    const labels = within(screen.getByRole('region', { name: 'Matchups' })).getAllByRole(
      'rowheader',
    );
    expect(labels[0]?.querySelector<HTMLElement>('.swatch')?.style.background).toBe(swatches[0]);
  });

  it('shows draws as their own slice of the first places only', () => {
    const withDraws = report(false);
    const [first] = withDraws.stats.decks;
    if (!first) throw new Error('no deck');
    // 3 of the 30 games have no sole winner: each counts once, whatever the seats that shared it.
    first.wins -= 3;
    first.draws = 6;
    render(<RunStats report={withDraws} onShowGames={vi.fn()} />);
    const wins = screen.getByRole('region', { name: 'Win rates' });
    const draws = within(wins).getByTitle(/Draws: 3 of 30 games/);
    expect(within(draws).getByText('10.0%')).toBeInTheDocument();
    expect(draws.querySelector('.place-axis')).toBeNull();
    fireEvent.change(within(wins).getByRole('combobox', { name: 'Place' }), {
      target: { value: '1' },
    });
    expect(within(wins).queryByText('Draws')).toBeNull();
  });

  it('highlights a slice with its key entry, from either of them', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const wins = screen.getByRole('region', { name: 'Win rates' });
    const key = within(wins).getByRole('button', { name: /Green Deck/ });
    const slice = wins.querySelector('path[data-deck="green"]');
    if (!slice) throw new Error('slice not found');
    fireEvent.pointerEnter(key);
    expect(slice).toHaveClass('active');
    expect(key).toHaveClass('active');
    fireEvent.pointerLeave(key);
    expect(slice).not.toHaveClass('active');
    fireEvent.pointerEnter(slice);
    expect(key).toHaveClass('active');
  });

  it('dims every other slice and key entry while one is highlighted', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const wins = screen.getByRole('region', { name: 'Win rates' });
    const root = wins.querySelector('.win-rates');
    expect(root).not.toHaveClass('has-active');
    const key = within(wins).getByRole('button', { name: /Green Deck/ });
    fireEvent.focus(key);
    expect(root).toHaveClass('has-active');
    expect(wins.querySelectorAll('.key-entry:not(.active)')).toHaveLength(2);
    fireEvent.blur(key);
    expect(root).not.toHaveClass('has-active');
  });

  it('opens the games of a deck from its key entry or its slice', () => {
    const onShowGames = vi.fn();
    render(<RunStats report={report(false)} onShowGames={onShowGames} />);
    const wins = screen.getByRole('region', { name: 'Win rates' });
    fireEvent.click(within(wins).getByRole('button', { name: /Blue Deck/ }));
    expect(onShowGames).toHaveBeenLastCalledWith({ deck: '2', vs: '' });
    const slice = wins.querySelector('path[data-deck="green"]');
    if (!slice) throw new Error('slice not found');
    fireEvent.click(slice);
    expect(onShowGames).toHaveBeenLastCalledWith({ deck: '1', vs: '' });
  });

  it('splits the turn order bar by wins and names every position', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const order = screen.getByRole('region', { name: 'Turn order' });
    for (const name of ['1st to play', '2nd to play', '3rd to play']) {
      expect(within(order).getByText(name)).toBeInTheDocument();
    }
    expect(order.querySelectorAll('.order-segment')).toHaveLength(3);
    expect(within(order).getAllByText('33.3%')).toHaveLength(3);
    expect(within(order).getAllByText('± 16.7%')).toHaveLength(3);
  });

  it('shows the matchups as a matrix sorted by win rate, with the record on hover', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const matrix = screen.getByRole('region', { name: 'Matchups' });
    expect(
      within(matrix)
        .getAllByRole('rowheader')
        .map((h) => h.textContent),
    ).toEqual(['Red Deck', 'Green Deck', 'Blue Deck']);
    const tile = within(matrix).getByRole('button', {
      name: /^Red Deck with Green Deck as an opponent/,
    });
    expect(tile).toHaveTextContent('60.0%');
    expect(tile).toHaveAttribute(
      'title',
      expect.stringMatching(
        /^Red Deck won 18 of 30 games with Green Deck as an opponent\. 95% interval/,
      ),
    );
    expect(tile).not.toHaveClass('muted');
    const reverse = within(matrix).getByRole('button', {
      name: /^Green Deck with Red Deck as an opponent/,
    });
    expect(reverse).toHaveTextContent('33.3%');
  });

  it('shows the mirror of a deck like any tile, and mutes the decks that did not meet', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const matrix = screen.getByRole('region', { name: 'Matchups' });
    const mirror = within(matrix).getByRole('button', {
      name: /^Red Deck with another copy of itself as an opponent: 50.0%/,
    });
    expect(mirror).not.toHaveClass('muted');
    expect(mirror).toHaveAttribute(
      'title',
      expect.stringContaining('won 3 of 6 games with another copy of itself as an opponent'),
    );
    expect(matrix.querySelectorAll('div.matrix-tile.muted')).toHaveLength(2);
    expect(matrix.querySelector('.matrix-note')).toBeNull();
  });

  it('says in its corner which deck wins and which deck is present', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const corner = screen.getByRole('region', { name: 'Matchups' }).querySelector('.matrix-corner');
    expect(corner).toHaveTextContent(
      'Win rate of the row deck ↓with the column deck as an opponent →',
    );
  });

  it('colors the tiles around the fair share of a seat', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const matrix = screen.getByRole('region', { name: 'Matchups' });
    // 3 seats: a third is neutral, so 33.3% is not red and 60.0% is greener than 40.0%.
    const color = (name: RegExp) => within(matrix).getByRole('button', { name }).style.background;
    expect(color(/^Green Deck with Red Deck/)).toBe('rgb(43, 51, 61)');
    expect(color(/^Red Deck with Green Deck/)).not.toBe(color(/^Red Deck with Blue Deck/));
  });

  it('shows the matrix of a run saved before the wins were counted muted, with a note', () => {
    render(<RunStats report={legacyReport()} onShowGames={vi.fn()} />);
    const matrix = screen.getByRole('region', { name: 'Matchups' });
    expect(matrix.querySelector('.matrix-note')).toHaveTextContent(
      'saved before the matrix counted games with the column deck as an opponent',
    );
    const tile = within(matrix).getByRole('button', {
      name: /^Red Deck with Green Deck as an opponent: 60.0%/,
    });
    expect(tile).toHaveClass('muted');
    expect(tile).toHaveAttribute('title', expect.stringContaining('pairs of seats'));
  });

  it('dims the tiles and labels outside the row and column of the hovered tile', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const matrix = screen.getByRole('region', { name: 'Matchups' });
    const dimmed = () => matrix.querySelectorAll('.dim').length;
    expect(dimmed()).toBe(0);
    const tile = within(matrix).getByRole('button', {
      name: /^Green Deck with Blue Deck as an opponent/,
    });
    fireEvent.pointerEnter(tile);
    // 9 cells and 6 labels: 4 cells and 4 labels are in neither the Green row nor the Blue column.
    expect(matrix.querySelectorAll('td.matrix-cell.dim')).toHaveLength(4);
    expect(matrix.querySelectorAll('.matrix-label.dim')).toHaveLength(4);
    const green = within(matrix).getAllByRole('rowheader')[1];
    expect(green?.querySelector('.matrix-label')).not.toHaveClass('dim');
    expect(tile.closest('td')).not.toHaveClass('dim');
    fireEvent.pointerLeave(tile);
    expect(dimmed()).toBe(0);
    fireEvent.focus(tile);
    expect(dimmed()).toBeGreaterThan(0);
    fireEvent.blur(tile);
    expect(dimmed()).toBe(0);
  });

  it('opens the games of a matchup by deck number', () => {
    const onShowGames = vi.fn();
    render(<RunStats report={report(false)} onShowGames={onShowGames} />);
    const matrix = screen.getByRole('region', { name: 'Matchups' });
    fireEvent.click(
      within(matrix).getByRole('button', { name: /^Green Deck with Blue Deck as an opponent/ }),
    );
    expect(onShowGames).toHaveBeenLastCalledWith({ deck: '1', vs: '2' });
    fireEvent.click(
      within(matrix).getByRole('button', { name: /^Red Deck with another copy of itself/ }),
    );
    expect(onShowGames).toHaveBeenLastCalledWith({ deck: '0', vs: '0' });
  });

  it('says when the run was stopped', () => {
    render(<RunStats report={report(true)} onShowGames={vi.fn()} />);
    expect(screen.getByRole('status')).toHaveTextContent(
      'This run was stopped after 30 of 1,000 games.',
    );
  });
});

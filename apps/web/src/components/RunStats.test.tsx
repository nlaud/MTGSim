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
      matrix: null,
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
      'Red Deck40.0%± 10.0%',
      'Green Deck33.3%± 10.0%',
      'Blue Deck26.7%± 10.0%',
    ]);
    expect(keys[0]).toHaveAttribute('title', expect.stringContaining('average place 1.87'));
    expect(keys[0]).toHaveAttribute('title', expect.stringContaining('0.25 mulligans'));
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
    const tile = within(matrix).getByRole('button', { name: /^Red Deck against Green Deck/ });
    expect(tile).toHaveTextContent('60.0%');
    expect(tile).toHaveAttribute(
      'title',
      expect.stringMatching(/18 wins, 10 losses, 2 ties in 30 games\. 95% interval/),
    );
    expect(tile).toHaveAttribute('title', expect.stringContaining('every pair of seats'));
    const reverse = within(matrix).getByRole('button', { name: /^Green Deck against Red Deck/ });
    expect(reverse).toHaveTextContent('33.3%');
  });

  it('mutes the tiles of decks that did not meet and the mirror of a deck', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const matrix = screen.getByRole('region', { name: 'Matchups' });
    const mirror = within(matrix).getByRole('button', { name: /^Red Deck against Red Deck/ });
    expect(mirror).toHaveClass('muted');
    expect(mirror).toHaveAttribute('title', expect.stringContaining('copy that plays first'));
    expect(matrix.querySelectorAll('div.matrix-tile.muted')).toHaveLength(2);
  });

  it('opens the games of a matchup by deck number', () => {
    const onShowGames = vi.fn();
    render(<RunStats report={report(false)} onShowGames={onShowGames} />);
    const matrix = screen.getByRole('region', { name: 'Matchups' });
    fireEvent.click(within(matrix).getByRole('button', { name: /^Green Deck against Blue Deck/ }));
    expect(onShowGames).toHaveBeenLastCalledWith({ deck: '1', vs: '2' });
    fireEvent.click(within(matrix).getByRole('button', { name: /^Red Deck against Red Deck/ }));
    expect(onShowGames).toHaveBeenLastCalledWith({ deck: '0', vs: '0' });
  });

  it('says when the run was stopped', () => {
    render(<RunStats report={report(true)} onShowGames={vi.fn()} />);
    expect(screen.getByRole('status')).toHaveTextContent(
      'This run was stopped after 30 of 1,000 games.',
    );
  });
});

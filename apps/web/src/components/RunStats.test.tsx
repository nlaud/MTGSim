import { fireEvent, render, screen, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { GameSet } from '../generated/GameSet';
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
        {
          a: 'green',
          b: 'blue',
          games: 30,
          a_wins: 16,
          b_wins: 14,
          ties: 0,
          a_win_rate: 16 / 30,
          a_ci_low: 0.35,
          a_ci_high: 0.7,
          mirror: false,
          turns: { mean: 11.2, median: 11, p90: 14 },
          ...set(30),
        },
        {
          a: 'red',
          b: 'red',
          games: 10,
          a_wins: 9,
          b_wins: 9,
          ties: 1,
          a_win_rate: 9 / 19,
          a_ci_low: 0.27,
          a_ci_high: 0.68,
          mirror: true,
          turns: { mean: 14.5, median: 14, p90: 18 },
          ...set(10),
        },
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
  it('shows average placement and every place of a three seat run', () => {
    render(<RunStats report={report(false)} onShowGames={vi.fn()} />);
    const decks = screen.getByRole('region', { name: 'Decks' });
    for (const place of ['1st', '2nd', '3rd']) {
      expect(within(decks).getByRole('columnheader', { name: place })).toBeInTheDocument();
    }
    const red = decks.querySelector('tr[data-deck="red"]');
    if (!(red instanceof HTMLElement)) throw new Error('red row not found');
    // The row shows the name of the deck, not its slug.
    expect(within(red).getByText('Red Deck')).toBeInTheDocument();
    expect(within(red).getByText('40.0%')).toBeInTheDocument();
    expect(within(red).getByText('1.87')).toBeInTheDocument();
    expect(within(red).getByText('8')).toBeInTheDocument();
    expect(screen.getByText(/With more than 2 seats, a matchup counts every pair/)).toBeVisible();
    expect(screen.getByText('3rd to play')).toBeInTheDocument();
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('opens the games of a deck and of a matchup by deck number', () => {
    const onShowGames = vi.fn();
    render(<RunStats report={report(false)} onShowGames={onShowGames} />);
    fireEvent.click(screen.getByRole('button', { name: 'Games of Blue Deck' }));
    expect(onShowGames).toHaveBeenLastCalledWith({ deck: '2', vs: '' });
    fireEvent.click(screen.getByRole('button', { name: 'Games of Green Deck against Blue Deck' }));
    expect(onShowGames).toHaveBeenLastCalledWith({ deck: '1', vs: '2' });
  });

  it('shows the length of every matchup and the mirror of a deck against itself', () => {
    const onShowGames = vi.fn();
    render(<RunStats report={report(false)} onShowGames={onShowGames} />);
    const matchups = screen.getByRole('region', { name: 'Matchups' });
    const pair = matchups.querySelector('tr[data-matchup="green|blue"]');
    const mirror = matchups.querySelector('tr[data-matchup="red|red"]');
    if (!(pair instanceof HTMLElement) || !(mirror instanceof HTMLElement)) {
      throw new Error('matchup rows not found');
    }
    expect(within(pair).getByText('11.2')).toHaveAttribute('title', 'median 11, p90 14');
    expect(within(pair).queryByText('Mirror')).toBeNull();
    // A deck against itself compares its copies by turn order.
    expect(within(mirror).getByText('Mirror')).toBeInTheDocument();
    expect(within(mirror).getByText('plays first')).toBeInTheDocument();
    expect(within(mirror).getByText('plays later')).toBeInTheDocument();
    expect(within(mirror).getByText('14.5')).toBeInTheDocument();
    expect(within(mirror).getByText('47.4%')).toBeInTheDocument();
    expect(screen.getByText(/the wins are those of the copy that plays first/)).toBeVisible();
    fireEvent.click(
      within(mirror).getByRole('button', { name: 'Games of Red Deck against Red Deck' }),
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

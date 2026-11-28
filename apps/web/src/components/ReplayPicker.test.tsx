import { render, screen, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { RunSummary } from '../generated/RunSummary';
import { ReplayPicker } from './ReplayPicker';

function run(name: string, unfinished: boolean): RunSummary {
  return {
    name,
    date: Date.UTC(2026, 10, 28, 9, 0),
    games: 100_000,
    keptGames: 2_500,
    decks: 2,
    playerCount: 2,
    bots: ['heuristic', 'search'],
    unfinished,
  };
}

describe('ReplayPicker', () => {
  beforeEach(() => {
    vi.stubGlobal(
      'fetch',
      vi.fn(() =>
        Promise.resolve({
          ok: true,
          json: () => Promise.resolve([run('running', true), run('done', false)]),
        }),
      ),
    );
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('lists the server runs and tags the unfinished ones', async () => {
    render(
      <MemoryRouter>
        <ReplayPicker onFile={vi.fn()} error={null} isLoading={false} />
      </MemoryRouter>,
    );

    const running = (await screen.findByRole('link', { name: 'running' })).closest('tr');
    const done = screen.getByRole('link', { name: 'done' }).closest('tr');
    if (!running || !done) throw new Error('run rows not found');

    expect(within(running).getByText('Unfinished')).toBeInTheDocument();
    expect(within(done).queryByText('Unfinished')).toBeNull();
    expect(within(done).getByText('100,000')).toBeInTheDocument();
    expect(within(done).getByText('2,500')).toBeInTheDocument();
    expect(within(done).getByText('heuristic, search')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'done' })).toHaveAttribute('href', '/replays?run=done');
  });
});

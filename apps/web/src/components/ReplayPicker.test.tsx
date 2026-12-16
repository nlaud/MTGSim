import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { RunSummary } from '../generated/RunSummary';
import { ReplayPicker } from './ReplayPicker';

function run(name: string, change: Partial<RunSummary> = {}): RunSummary {
  return {
    name,
    date: Date.UTC(2026, 10, 28, 9, 0),
    games: 100_000,
    keptGames: 2_500,
    decks: 2,
    playerCount: 2,
    bots: ['heuristic', 'search'],
    unfinished: false,
    stopped: false,
    progress: null,
    ...change,
  };
}

const RUNS = [
  run('playing', {
    progress: { done: 250, total: 1000, gamesPerSecond: 50, stopping: false },
  }),
  run('cut', { unfinished: true }),
  run('halted', { stopped: true }),
  run('done'),
];

describe('ReplayPicker', () => {
  const calls: { url: string; method: string }[] = [];

  beforeEach(() => {
    calls.length = 0;
    vi.stubGlobal(
      'fetch',
      vi.fn((url: string, init?: RequestInit) => {
        calls.push({ url, method: init?.method ?? 'GET' });
        const body = url === '/api/decks' ? [] : url === '/api/runs' ? RUNS : null;
        return Promise.resolve({ ok: true, json: () => Promise.resolve(body) });
      }),
    );
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  function renderPicker() {
    render(
      <MemoryRouter>
        <ReplayPicker onFile={vi.fn()} onRunStarted={vi.fn()} error={null} isLoading={false} />
      </MemoryRouter>,
    );
  }

  async function row(name: string): Promise<HTMLElement> {
    const link = await screen.findByRole('link', { name });
    const tr = link.closest('tr');
    if (!tr) throw new Error(`row ${name} not found`);
    return tr;
  }

  it('lists the server runs and tags the playing, unfinished and stopped ones', async () => {
    renderPicker();

    const playing = await row('playing');
    expect(within(playing).getByText('Playing')).toBeInTheDocument();
    expect(within(playing).getByText('250 / 1,000')).toBeInTheDocument();
    expect(within(playing).getByRole('progressbar')).toHaveAttribute('aria-valuenow', '250');
    expect(within(playing).getByRole('button', { name: 'Stop playing' })).toBeEnabled();
    expect(within(playing).queryByRole('button', { name: 'Delete playing' })).toBeNull();

    expect(within(await row('cut')).getByText('Unfinished')).toBeInTheDocument();
    expect(within(await row('halted')).getByText('Stopped')).toBeInTheDocument();

    const done = await row('done');
    expect(within(done).queryByText(/Unfinished|Stopped|Playing/)).toBeNull();
    expect(within(done).getByText('100,000')).toBeInTheDocument();
    expect(within(done).getByText('2,500')).toBeInTheDocument();
    expect(within(done).getByText('heuristic, search')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'done' })).toHaveAttribute('href', '/replays?run=done');
    expect(screen.queryByText(/Start one above/)).toBeNull();
  });

  it('opens the new run flow from the plus button by the runs heading', async () => {
    renderPicker();
    await row('done');
    expect(screen.queryByRole('region', { name: 'Start a run' })).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'New run' }));
    const dialog = await screen.findByRole('dialog', { name: 'New run' });
    expect(await within(dialog).findByText(/No saved decks/)).toBeInTheDocument();

    fireEvent.keyDown(dialog, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('deletes a run after the confirmation, and stops a playing run', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValueOnce(false).mockReturnValue(true);
    renderPicker();
    const done = await row('done');

    fireEvent.click(within(done).getByRole('button', { name: 'Delete done' }));
    expect(confirm).toHaveBeenCalledWith(
      'Delete the run "done" and its 2,500 replays? This cannot be undone.',
    );
    expect(calls.some((c) => c.method === 'DELETE')).toBe(false);

    fireEvent.click(within(done).getByRole('button', { name: 'Delete done' }));
    await waitFor(() => {
      expect(calls).toContainEqual({ url: '/api/runs/done', method: 'DELETE' });
    });

    fireEvent.click(within(await row('playing')).getByRole('button', { name: 'Stop playing' }));
    await waitFor(() => {
      expect(calls).toContainEqual({ url: '/api/runs/playing/stop', method: 'POST' });
    });
  });
});

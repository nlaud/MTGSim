import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { GamePage } from '../generated/GamePage';
import type { PackInfo } from '../generated/PackInfo';
import { GameBrowser } from './GameBrowser';

const info: PackInfo = {
  packId: null,
  run: 'alpha',
  engineVersion: '0.1.0',
  playerCount: 3,
  gameCount: 120,
  deckSizes: [40, 40, 40],
  deckNames: ['red', 'green', ''],
  botNames: ['heuristic'],
  truncated: false,
  truncationReason: null,
};

function page(total: number, offset: number, games: number[]): GamePage {
  return {
    total,
    offset,
    limit: 50,
    games: games.map((game) => ({
      game,
      seed: game,
      decks: [0, 1, 2],
      bots: ['heuristic', 'heuristic', 'random'],
      placements: [2, 1, 2],
      startingPlayer: 0,
      turns: 9,
      decisions: 100,
      mulligans: [0, 1, 0],
      capped: game === 7,
      engineError: false,
    })),
  };
}

describe('GameBrowser', () => {
  const urls: string[] = [];

  beforeEach(() => {
    urls.length = 0;
    vi.stubGlobal(
      'fetch',
      vi.fn((url: string) => {
        urls.push(url);
        const body = url.includes('/games?')
          ? url.includes('winner=2')
            ? page(1, 0, [7])
            : page(120, 0, [5, 6])
          : info;
        return Promise.resolve({ ok: true, json: () => Promise.resolve(body) });
      }),
    );
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('lists the seats of every game and opens one', async () => {
    const onOpen = vi.fn();
    render(
      <GameBrowser
        source={{ kind: 'run', name: 'alpha' }}
        closeLabel="All runs"
        onClose={vi.fn()}
        onOpen={onOpen}
      />,
    );
    await screen.findByText('#5');
    expect(screen.getByText('1 - 2 of 120 games')).toBeInTheDocument();
    expect(screen.getAllByText('Seat 3').length).toBeGreaterThan(0);
    expect(screen.getAllByText('red').length).toBeGreaterThan(0);
    expect(screen.getAllByText('green').length).toBeGreaterThan(0);
    expect(screen.getAllByText('Deck 3').length).toBeGreaterThan(0);
    expect(screen.queryByText('Deck 1')).not.toBeInTheDocument();
    expect(screen.getAllByText('1st')).toHaveLength(2);
    fireEvent.click(screen.getByText('#6'));
    expect(onOpen).toHaveBeenCalledWith(6);
    fireEvent.keyDown(screen.getByText('#5').closest('tr') as HTMLElement, { key: 'Enter' });
    expect(onOpen).toHaveBeenCalledWith(5);
    expect(screen.queryByRole('button', { name: /Open/ })).not.toBeInTheDocument();
  });

  it('sends the filters to the server and shows the cap', async () => {
    render(
      <GameBrowser
        source={{ kind: 'run', name: 'alpha' }}
        closeLabel="All runs"
        onClose={vi.fn()}
        onOpen={vi.fn()}
      />,
    );
    await screen.findByText('#5');
    fireEvent.change(screen.getByLabelText('Winner'), { target: { value: '2' } });
    await screen.findByText('#7');
    await waitFor(() => {
      expect(urls.some((u) => u.includes('winner=2') && u.includes('offset=0'))).toBe(true);
    });
    expect(screen.getByText('Turn cap')).toBeInTheDocument();
    expect(screen.getByText('1 - 1 of 1 games')).toBeInTheDocument();
  });
});

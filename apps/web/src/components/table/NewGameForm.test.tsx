import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import * as api from '../../api';
import type { DeckSummary } from '../../generated/DeckSummary';
import { NewGameForm } from './NewGameForm';

const deck = { slug: 'deck-a', name: 'Deck A', cardCount: 60 } as unknown as DeckSummary;

afterEach(() => {
  vi.restoreAllMocks();
});

describe('NewGameForm', () => {
  it('shows a spinner while the decks load', async () => {
    let resolve: (decks: DeckSummary[]) => void = () => undefined;
    vi.spyOn(api, 'listDecks').mockReturnValue(
      new Promise((r) => {
        resolve = r;
      }),
    );
    render(<NewGameForm onGameStarted={vi.fn()} />);

    const loading = screen.getByRole('status');
    expect(loading).toHaveTextContent('Loading decks');
    expect(loading.querySelector('.spinner')).not.toBeNull();

    resolve([deck]);
    expect(await screen.findByRole('button', { name: 'Start Game' })).toBeInTheDocument();
    expect(screen.queryByText('Loading decks')).toBeNull();
  });

  it('shows a spinner on the start button while the game starts', async () => {
    vi.spyOn(api, 'listDecks').mockResolvedValue([deck]);
    vi.spyOn(api, 'createGame').mockReturnValue(new Promise(() => undefined));
    render(<NewGameForm onGameStarted={vi.fn()} />);

    fireEvent.click(await screen.findByRole('button', { name: 'Start Game' }));
    const starting = await screen.findByRole('button', { name: 'Starting game' });
    expect(starting).toBeDisabled();
    expect(starting.querySelector('.spinner')).not.toBeNull();
  });
});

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

  it('selects format and updates seat count to 4 for Commander', async () => {
    vi.spyOn(api, 'listDecks').mockResolvedValue([deck]);
    const createGameSpy = vi.spyOn(api, 'createGame').mockResolvedValue('g1');
    render(<NewGameForm onGameStarted={vi.fn()} />);

    const formatSelect = await screen.findByLabelText('Format');
    expect(formatSelect).toBeInTheDocument();

    fireEvent.change(formatSelect, { target: { value: 'commander' } });
    expect(formatSelect).toHaveValue('commander');

    // 4 seats should now be active
    const seat4Btn = screen.getByRole('button', { name: /4 seats/i });
    expect(seat4Btn).toHaveClass('active');

    fireEvent.click(screen.getByRole('button', { name: 'Start Game' }));
    expect(createGameSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        format: 'commander',
        deckSlugs: ['deck-a', 'deck-a', 'deck-a', 'deck-a'],
      }),
    );
  });

  it('gives each seat a deck of the picked format and offers at most four seats', async () => {
    const summary = (slug: string, format: string) =>
      ({ slug, name: slug, format, cardCount: 100 }) as unknown as DeckSummary;
    vi.spyOn(api, 'listDecks').mockResolvedValue([
      summary('modern-a', 'modern'),
      summary('cmd-a', 'commander'),
      summary('modern-b', 'modern'),
      summary('cmd-b', 'commander'),
    ]);
    vi.spyOn(api, 'listFormats').mockResolvedValue([
      {
        key: 'commander',
        displayName: 'Commander',
        minPlayers: 2,
        maxPlayers: 6,
        startingLife: 40,
        deck: {
          minSize: 100,
          maxSize: 100,
          copyLimit: 1,
          sideboardMax: 0,
          legalityKey: 'commander',
          commander: {
            countIncludesCommander: true,
            allowPlaneswalkerCommander: false,
            colorlessCommanderBasics: false,
          },
        },
      },
    ]);
    const createGameSpy = vi.spyOn(api, 'createGame').mockResolvedValue('g1');
    render(<NewGameForm onGameStarted={vi.fn()} />);

    fireEvent.change(await screen.findByLabelText('Format'), { target: { value: 'commander' } });
    expect(await screen.findByText('Commander: 40 life, commanders start in the command zone.'));
    expect(screen.queryByRole('button', { name: /5 seats/i })).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Start Game' }));
    expect(createGameSpy).toHaveBeenCalledWith(
      expect.objectContaining({ deckSlugs: ['cmd-a', 'cmd-a', 'cmd-b', 'cmd-b'] }),
    );
  });
});

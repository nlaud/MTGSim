import { fireEvent, render, screen, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, describe, expect, it, vi } from 'vitest';
import * as api from '../../api';
import type { DeckSummary } from '../../generated/DeckSummary';
import { NewGameForm } from './NewGameForm';

function summary(
  slug: string,
  name: string,
  format: DeckSummary['format'] = 'modern',
): DeckSummary {
  return {
    slug,
    name,
    format,
    faceCard: { name: `${name} face`, printingId: null },
    cardCount: 60,
    problemCount: 0,
    isLegal: true,
  };
}

const DECKS = [
  summary('deck-a', 'Deck A'),
  summary('deck-b', 'Deck B'),
  summary('deck-c', 'Deck C'),
  summary('cmd-a', 'Cmd A', 'commander'),
];

afterEach(() => {
  vi.restoreAllMocks();
});

function renderForm() {
  render(
    <MemoryRouter>
      <NewGameForm onGameStarted={vi.fn()} />
    </MemoryRouter>,
  );
}

async function pick(name: string) {
  const dialog = await screen.findByRole('dialog', { name: 'Choose a deck' });
  fireEvent.click(within(dialog).getByRole('button', { name }));
}

describe('NewGameForm', () => {
  it('shows a spinner while the decks load', async () => {
    let resolve: (decks: DeckSummary[]) => void = () => undefined;
    vi.spyOn(api, 'listDecks').mockReturnValue(
      new Promise((r) => {
        resolve = r;
      }),
    );
    renderForm();

    const loading = screen.getByRole('status');
    expect(loading).toHaveTextContent('Loading decks');
    expect(loading.querySelector('.spinner')).not.toBeNull();

    resolve(DECKS);
    expect(await screen.findByRole('button', { name: 'Start Game' })).toBeInTheDocument();
    expect(screen.queryByText('Loading decks')).toBeNull();
  });

  it('shows a spinner on the start button while the game starts', async () => {
    vi.spyOn(api, 'listDecks').mockResolvedValue(DECKS);
    vi.spyOn(api, 'createGame').mockReturnValue(new Promise(() => undefined));
    renderForm();

    fireEvent.click(await screen.findByRole('button', { name: 'Start Game' }));
    const starting = await screen.findByRole('button', { name: 'Starting game' });
    expect(starting).toBeDisabled();
    expect(starting.querySelector('.spinner')).not.toBeNull();
  });

  it('starts with the first two decks and no heading or format sentence', async () => {
    vi.spyOn(api, 'listDecks').mockResolvedValue(DECKS);
    const createGameSpy = vi.spyOn(api, 'createGame').mockResolvedValue('g1');
    renderForm();

    const tiles = await screen.findByRole('group', { name: 'Decks' });
    expect(within(tiles).getByRole('button', { name: 'Change Deck A' })).toBeInTheDocument();
    expect(within(tiles).getByRole('button', { name: 'Change Deck B' })).toBeInTheDocument();
    expect(screen.queryByRole('heading')).toBeNull();
    expect(screen.queryByText(/60 cards|life/)).toBeNull();
    expect(screen.queryByLabelText('Seed')).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Start Game' }));
    expect(createGameSpy).toHaveBeenCalledWith({
      deckSlugs: ['deck-a', 'deck-b'],
      seed: null,
      config: null,
    });
  });

  it('adds a seat with the plus tile, swaps a deck by its tile and removes decks', async () => {
    vi.spyOn(api, 'listDecks').mockResolvedValue(DECKS);
    const createGameSpy = vi.spyOn(api, 'createGame').mockResolvedValue('g1');
    renderForm();
    await screen.findByRole('group', { name: 'Decks' });

    fireEvent.click(screen.getByRole('button', { name: 'Add a deck' }));
    await pick('Deck C');
    expect(screen.queryByRole('dialog')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Change Deck A' }));
    await pick('Cmd A');
    fireEvent.click(screen.getByRole('button', { name: 'Start Game' }));
    expect(createGameSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ deckSlugs: ['cmd-a', 'deck-b', 'deck-c'] }),
    );

    fireEvent.click(screen.getByRole('button', { name: 'Remove Cmd A' }));
    fireEvent.click(screen.getByRole('button', { name: 'Remove Deck B' }));
    expect(await screen.findByRole('button', { name: 'Start Game' })).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: 'Remove Deck C' }));
    expect(screen.getByRole('button', { name: 'Add a deck' })).toBeInTheDocument();
  });

  it('hides the plus tile at the seat limit', async () => {
    vi.spyOn(api, 'listDecks').mockResolvedValue(DECKS);
    renderForm();
    await screen.findByRole('group', { name: 'Decks' });

    fireEvent.click(screen.getByRole('button', { name: 'Add a deck' }));
    await pick('Deck C');
    expect(screen.getByRole('button', { name: 'Add a deck' })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Add a deck' }));
    await pick('Deck C');
    expect(screen.queryByRole('button', { name: 'Add a deck' })).toBeNull();
  });

  it('keeps Format and Seed under More, and sends the chosen format', async () => {
    vi.spyOn(api, 'listDecks').mockResolvedValue(DECKS);
    const createGameSpy = vi.spyOn(api, 'createGame').mockResolvedValue('g1');
    renderForm();
    await screen.findByRole('group', { name: 'Decks' });

    const more = screen.getByRole('button', { name: 'More' });
    expect(more).toHaveAttribute('aria-expanded', 'false');
    fireEvent.click(more);
    expect(more).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByLabelText('Format')).toHaveValue('decks');
    expect(screen.getByRole('option', { name: 'Match the decks (Modern)' })).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText('Format'), { target: { value: 'commander' } });
    fireEvent.change(screen.getByLabelText('Seed'), { target: { value: '42' } });

    fireEvent.click(screen.getByRole('button', { name: 'Start Game' }));
    expect(createGameSpy).toHaveBeenCalledWith({
      deckSlugs: ['deck-a', 'deck-b'],
      seed: 42,
      config: null,
      format: 'commander',
    });
  });

  it('refuses a seed that is not a whole number', async () => {
    vi.spyOn(api, 'listDecks').mockResolvedValue(DECKS);
    const createGameSpy = vi.spyOn(api, 'createGame').mockResolvedValue('g1');
    renderForm();
    await screen.findByRole('group', { name: 'Decks' });

    fireEvent.click(screen.getByRole('button', { name: 'More' }));
    fireEvent.change(screen.getByLabelText('Seed'), { target: { value: '1.5' } });
    fireEvent.click(screen.getByRole('button', { name: 'Start Game' }));
    expect(await screen.findByText(/The seed must be a whole number/)).toBeInTheDocument();
    expect(createGameSpy).not.toHaveBeenCalled();
  });

  it('opens a picker sorted by format and name, and closes it with Escape or a click outside', async () => {
    vi.spyOn(api, 'listDecks').mockResolvedValue([
      summary('z-modern', 'Zed', 'modern'),
      summary('cmd', 'Cmd', 'commander'),
      summary('a-modern', 'Alpha', 'modern'),
      { ...summary('std', 'Std', 'standard'), faceCard: { name: 'Lone Face', printingId: 'p1' } },
    ]);
    renderForm();
    await screen.findByRole('group', { name: 'Decks' });

    fireEvent.click(screen.getByRole('button', { name: 'Change Zed' }));
    const dialog = await screen.findByRole('dialog', { name: 'Choose a deck' });
    expect(
      within(dialog)
        .getAllByRole('heading', { level: 4 })
        .map((h) => h.textContent),
    ).toEqual(['Standard', 'Modern', 'Commander']);
    expect(
      within(dialog)
        .getAllByRole('button')
        .map((b) => b.getAttribute('aria-label')),
    ).toEqual(['Std', 'Alpha', 'Zed', 'Cmd']);
    expect(dialog.querySelector('img')?.getAttribute('src')).toBe('/api/images/p1/0/grid?v=2');
    expect(within(dialog).getByRole('button', { name: 'Zed' })).toHaveAttribute(
      'aria-current',
      'true',
    );

    fireEvent.keyDown(dialog, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Add a deck' }));
    const reopened = await screen.findByRole('dialog', { name: 'Choose a deck' });
    const backdrop = reopened.closest('.modal-backdrop');
    if (!backdrop) throw new Error('the picker has no backdrop');
    fireEvent.mouseDown(backdrop);
    fireEvent.click(backdrop);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('shows the missing face card of a deck as a named placeholder', async () => {
    vi.spyOn(api, 'listDecks').mockResolvedValue([
      summary('deck-a', 'Deck A'),
      summary('deck-b', 'Deck B'),
    ]);
    renderForm();
    const tiles = await screen.findByRole('group', { name: 'Decks' });
    expect(tiles.querySelectorAll('.deck-face-ph')).toHaveLength(2);
    expect(tiles).toHaveTextContent('Deck A face');
  });

  it('points to the Decks screen when no deck is saved', async () => {
    vi.spyOn(api, 'listDecks').mockResolvedValue([]);
    renderForm();
    expect(await screen.findByText(/No saved decks/)).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Create one' })).toHaveAttribute('href', '/decks');
    expect(screen.queryByRole('button', { name: 'Start Game' })).toBeNull();
  });
});

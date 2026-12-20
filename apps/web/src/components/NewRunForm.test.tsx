import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DeckSummary } from '../generated/DeckSummary';
import type { FormatInfo } from '../generated/FormatInfo';
import { NewRunForm } from './NewRunForm';

function deck(slug: string, name: string): DeckSummary {
  return {
    slug,
    name,
    format: 'modern',
    faceCard: { name: `${name} face`, printingId: null },
    cardCount: 60,
    problemCount: 0,
    isLegal: true,
  };
}

function format(key: FormatInfo['key'], min: number, max: number, life: number): FormatInfo {
  return {
    key,
    displayName: key,
    minPlayers: min,
    maxPlayers: max,
    startingLife: life,
    deck: {
      minSize: 0,
      maxSize: null,
      copyLimit: null,
      sideboardMax: null,
      legalityKey: null,
      commander: null,
    },
  };
}

const FORMATS = [
  format('freeform', 1, 8, 20),
  format('standard', 2, 6, 20),
  format('commander', 2, 6, 40),
];

const DECKS = [deck('red', 'Red Aggro'), deck('green', 'Green Ramp'), deck('blue', 'Blue Tempo')];

describe('NewRunForm', () => {
  let posted: unknown[] = [];

  beforeEach(() => {
    posted = [];
    vi.stubGlobal(
      'fetch',
      vi.fn((url: string, init?: RequestInit) => {
        if (url === '/api/runs' && init?.method === 'POST') {
          posted.push(JSON.parse(init.body as string));
          return Promise.resolve({
            ok: true,
            json: () => Promise.resolve({ report: null, progress: null, error: null }),
          });
        }
        if (url === '/api/formats') {
          return Promise.resolve({ ok: true, json: () => Promise.resolve(FORMATS) });
        }
        return Promise.resolve({ ok: true, json: () => Promise.resolve(DECKS) });
      }),
    );
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  const renderForm = async (onStarted = vi.fn()) => {
    render(
      <MemoryRouter>
        <NewRunForm onStarted={onStarted} />
      </MemoryRouter>,
    );
    await screen.findByRole('group', { name: 'Decks' });
    return onStarted;
  };

  const addDeck = async (name: string) => {
    fireEvent.click(screen.getByRole('button', { name: 'Add a deck' }));
    const dialog = await screen.findByRole('dialog', { name: 'Choose a deck' });
    fireEvent.click(within(dialog).getByRole('button', { name }));
  };

  const more = () => {
    fireEvent.click(screen.getByRole('button', { name: 'More' }));
  };

  it('starts with the first two decks, a bot on each tile and no filler text', async () => {
    const onStarted = await renderForm();
    expect(screen.getByRole('button', { name: 'Change Red Aggro' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Change Green Ramp' })).toBeInTheDocument();
    expect(screen.queryByText(/Every game seats|Add the decks|Decks and bots/)).toBeNull();
    expect(screen.queryByLabelText('Run name')).toBeNull();

    fireEvent.change(screen.getByLabelText('Bot for Green Ramp'), { target: { value: 'random' } });
    more();
    fireEvent.change(screen.getByLabelText('Run name'), { target: { value: 'pod check' } });
    fireEvent.change(screen.getByLabelText('Games'), { target: { value: '300' } });
    fireEvent.change(screen.getByLabelText('Replays'), { target: { value: 'sample' } });
    fireEvent.change(screen.getByLabelText('Sample'), { target: { value: '25' } });
    fireEvent.click(screen.getByRole('button', { name: 'Start run' }));
    await waitFor(() => {
      expect(onStarted).toHaveBeenCalledWith('pod check');
    });
    expect(posted).toEqual([
      {
        name: 'pod check',
        decks: ['red', 'green'],
        bots: ['heuristic', 'random'],
        players: 2,
        format: 'modern',
        games: 300,
        seed: 1,
        keep: 'sample:25',
      },
    ]);
  });

  it('seats every deck by default and plays groups in turn when Seats is lower', async () => {
    await renderForm();
    await addDeck('Blue Tempo');
    fireEvent.click(screen.getByRole('button', { name: 'Start run' }));
    await waitFor(() => {
      expect(posted).toHaveLength(1);
    });
    expect(posted[0]).toMatchObject({ decks: ['red', 'green', 'blue'], players: 3 });

    more();
    fireEvent.change(screen.getByLabelText('Seats'), { target: { value: '2' } });
    fireEvent.click(screen.getByRole('button', { name: 'Start run' }));
    await waitFor(() => {
      expect(posted).toHaveLength(2);
    });
    expect(posted[1]).toMatchObject({ players: 2 });

    fireEvent.change(screen.getByLabelText('Seats'), { target: { value: '4' } });
    expect(screen.getByText('3 decks cannot fill 4 seats')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Start run' })).toBeDisabled();
  });

  it('adds the same deck twice for mirror games, with a bot for each copy', async () => {
    const onStarted = await renderForm();
    fireEvent.click(screen.getByRole('button', { name: 'Remove Green Ramp' }));
    await addDeck('Red Aggro');
    expect(screen.getByRole('button', { name: 'Change Red Aggro (1)' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Change Red Aggro (2)' })).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText('Bot for Red Aggro (2)'), {
      target: { value: 'search' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Start run' }));
    await waitFor(() => {
      expect(onStarted).toHaveBeenCalled();
    });
    expect(posted[0]).toMatchObject({ decks: ['red', 'red'], bots: ['heuristic', 'search'] });

    fireEvent.click(screen.getByRole('button', { name: 'Remove Red Aggro (1)' }));
    expect(screen.getByLabelText('Bot for Red Aggro')).toHaveValue('search');
  });

  it('starts a run of one deck, and not a run of none', async () => {
    await renderForm();
    fireEvent.click(screen.getByRole('button', { name: 'Remove Green Ramp' }));
    expect(screen.getByRole('button', { name: 'Start run' })).toBeEnabled();
    fireEvent.click(screen.getByRole('button', { name: 'Remove Red Aggro' }));
    expect(screen.getByRole('button', { name: 'Start run' })).toBeDisabled();
  });

  it('refuses a game count that is not a whole number', async () => {
    await renderForm();
    const start = screen.getByRole('button', { name: 'Start run' });
    expect(start).toBeEnabled();
    fireEvent.change(screen.getByLabelText('Games'), { target: { value: '1.5' } });
    expect(screen.getByLabelText('Games')).toHaveAttribute('aria-invalid', 'true');
    expect(start).toBeDisabled();
    fireEvent.change(screen.getByLabelText('Games'), { target: { value: '0' } });
    expect(start).toBeDisabled();
  });

  it('follows the seat range of the format', async () => {
    await renderForm();
    more();
    const seatValues = () =>
      within(screen.getByLabelText('Seats'))
        .getAllByRole('option')
        .map((o) => o.textContent);
    expect(seatValues()).toEqual(['Match the decks', '2', '3', '4']);

    fireEvent.change(screen.getByLabelText('Format'), { target: { value: 'freeform' } });
    await waitFor(() => {
      expect(seatValues()).toEqual(['Match the decks', '2', '3', '4', '5', '6', '7', '8']);
    });

    fireEvent.change(screen.getByLabelText('Format'), { target: { value: 'commander' } });
    await waitFor(() => {
      expect(seatValues()).toEqual(['Match the decks', '2', '3', '4', '5', '6']);
    });
    fireEvent.change(screen.getByLabelText('Seats'), { target: { value: '6' } });
    fireEvent.change(screen.getByLabelText('Format'), { target: { value: 'freeform' } });
    expect(screen.getByLabelText('Seats')).toHaveValue('6');
  });
});

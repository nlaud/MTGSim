import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DeckSummary } from '../generated/DeckSummary';
import { NewRunForm } from './NewRunForm';

function deck(slug: string, name: string): DeckSummary {
  return { slug, name, format: 'modern', cardCount: 60, problemCount: 0, isLegal: true };
}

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
        return Promise.resolve({ ok: true, json: () => Promise.resolve(DECKS) });
      }),
    );
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  const addDeck = (slug: string) => {
    fireEvent.change(screen.getByLabelText('Add a deck'), { target: { value: slug } });
  };

  it('fills three seats from three decks and starts the run', async () => {
    const onStarted = vi.fn();
    render(<NewRunForm onStarted={onStarted} />);
    await screen.findByRole('option', { name: 'Red Aggro' });
    const start = screen.getByRole('button', { name: 'Start run' });
    expect(start).toBeDisabled();
    expect(screen.getByText('Add the decks to play.')).toBeInTheDocument();

    addDeck('red');
    addDeck('green');
    fireEvent.change(screen.getByLabelText('Seats'), { target: { value: '3' } });
    expect(
      screen.getByText('2 decks cannot fill 3 seats: add 1 more, or play one deck in every seat.'),
    ).toBeInTheDocument();
    expect(start).toBeDisabled();

    addDeck('blue');
    expect(screen.getByText('Every game seats these 3 decks.')).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText('Bot for Green Ramp'), { target: { value: 'random' } });
    fireEvent.change(screen.getByLabelText('Run name'), { target: { value: 'pod check' } });
    fireEvent.change(screen.getByLabelText('Games'), { target: { value: '300' } });
    fireEvent.change(screen.getByLabelText('Replays to keep'), { target: { value: 'sample' } });
    fireEvent.change(screen.getByLabelText('Games in the sample'), { target: { value: '25' } });
    expect(start).toBeEnabled();

    fireEvent.click(start);
    await waitFor(() => {
      expect(onStarted).toHaveBeenCalledWith('pod check');
    });
    expect(posted).toEqual([
      {
        name: 'pod check',
        decks: ['red', 'green', 'blue'],
        bots: ['heuristic', 'random', 'heuristic'],
        players: 3,
        format: 'freeform',
        games: 300,
        seed: 1,
        keep: 'sample:25',
      },
    ]);
  });

  it('adds the same deck twice for mirror games, with a bot for each copy', async () => {
    const onStarted = vi.fn();
    render(<NewRunForm onStarted={onStarted} />);
    await screen.findByRole('option', { name: 'Red Aggro' });
    addDeck('red');
    addDeck('red');
    expect(screen.getByText('Red Aggro (1)')).toBeInTheDocument();
    expect(screen.getByText('Red Aggro (2)')).toBeInTheDocument();
    expect(
      screen.getByText('Every game seats these 2 decks. A deck added twice plays mirror games.'),
    ).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText('Bot for Red Aggro (2)'), {
      target: { value: 'search' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Start run' }));
    await waitFor(() => {
      expect(onStarted).toHaveBeenCalled();
    });
    expect(posted[0]).toMatchObject({ decks: ['red', 'red'], bots: ['heuristic', 'search'] });

    // Removing one copy leaves the other, without a number.
    fireEvent.click(screen.getByRole('button', { name: 'Remove Red Aggro (1)' }));
    expect(screen.getByText('Red Aggro', { selector: '.entrant-name' })).toBeInTheDocument();
    expect(screen.getByLabelText('Bot for Red Aggro')).toHaveValue('search');
  });

  it('refuses a game count that is not a whole number', async () => {
    render(<NewRunForm onStarted={vi.fn()} />);
    await screen.findByRole('option', { name: 'Red Aggro' });
    addDeck('red');
    const start = screen.getByRole('button', { name: 'Start run' });
    expect(screen.getByText('Every seat plays this deck.')).toBeInTheDocument();
    expect(start).toBeEnabled();
    fireEvent.change(screen.getByLabelText('Games'), { target: { value: '1.5' } });
    expect(screen.getByLabelText('Games')).toHaveAttribute('aria-invalid', 'true');
    expect(start).toBeDisabled();
    fireEvent.change(screen.getByLabelText('Games'), { target: { value: '0' } });
    expect(start).toBeDisabled();
  });
});

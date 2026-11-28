import { useEffect, useState } from 'react';
import type { SyntheticEvent } from 'react';
import { createGame, listDecks } from '../../api';
import { Spinner } from '../CardImage';
import type { DeckSummary } from '../../generated/DeckSummary';

interface NewGameFormProps {
  onGameStarted: (gameId: string) => void;
  errorMessage?: string | null;
}

export function NewGameForm({ onGameStarted, errorMessage }: NewGameFormProps) {
  const [seatCount, setSeatCount] = useState<number>(2);
  const [decks, setDecks] = useState<DeckSummary[]>([]);
  const [selectedDecks, setSelectedDecks] = useState<string[]>(['', '', '', '']);
  const [seed, setSeed] = useState<string>('');
  const [loading, setLoading] = useState(true);
  const [submitting, setSubmitting] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  useEffect(() => {
    listDecks()
      .then((deckList) => {
        setDecks(deckList);
        if (deckList.length > 0) {
          setSelectedDecks([
            deckList[0]?.slug ?? '',
            deckList[1]?.slug ?? deckList[0]?.slug ?? '',
            deckList[2]?.slug ?? deckList[0]?.slug ?? '',
            deckList[3]?.slug ?? deckList[0]?.slug ?? '',
          ]);
        }
        setLoading(false);
      })
      .catch((err: unknown) => {
        setFormError(err instanceof Error ? err.message : 'Failed to load decks');
        setLoading(false);
      });
  }, []);

  const handleSeatCountChange = (count: number) => {
    setSeatCount(count);
  };

  const handleDeckChange = (seatIndex: number, slug: string) => {
    const updated = [...selectedDecks];
    updated[seatIndex] = slug;
    setSelectedDecks(updated);
  };

  const handleSubmit = async (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    setFormError(null);
    setSubmitting(true);

    const chosenSlugs = selectedDecks.slice(0, seatCount);
    for (let i = 0; i < seatCount; i++) {
      if (!chosenSlugs[i]) {
        setFormError(`Please select a deck for Seat ${(i + 1).toString()}`);
        setSubmitting(false);
        return;
      }
    }

    const trimmedSeed = seed.trim();
    const parsedSeed = trimmedSeed === '' ? null : Number(trimmedSeed);
    if (parsedSeed !== null && !(Number.isSafeInteger(parsedSeed) && parsedSeed >= 0)) {
      setFormError(
        `The seed must be a whole number from 0 to ${Number.MAX_SAFE_INTEGER.toString()}`,
      );
      setSubmitting(false);
      return;
    }

    try {
      const gameId = await createGame({
        deckSlugs: chosenSlugs,
        seed: parsedSeed,
        config: null,
      });
      onGameStarted(gameId);
    } catch (err: unknown) {
      setFormError(err instanceof Error ? err.message : 'Failed to start game');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="new-game-container">
      <div className="new-game-card">
        <h2>Start a New Game</h2>

        {errorMessage && <div className="notice-banner error">{errorMessage}</div>}
        {formError && <div className="notice-banner error">{formError}</div>}

        {loading ? (
          <div className="new-game-loading" role="status">
            <Spinner />
            Loading decks
          </div>
        ) : decks.length === 0 ? (
          <div className="empty-decks-notice">
            <p>No saved decks found.</p>
            <p>
              Please create or import at least one deck in the Decks screen before starting a game.
            </p>
          </div>
        ) : (
          <form
            onSubmit={(e) => {
              void handleSubmit(e);
            }}
            className="new-game-form"
          >
            <div className="form-group">
              <label>Number of Seats</label>
              <div className="seat-buttons">
                {[2, 3, 4].map((count) => (
                  <button
                    key={count}
                    type="button"
                    className={`seat-btn ${seatCount === count ? 'active' : ''}`}
                    onClick={() => {
                      handleSeatCountChange(count);
                    }}
                  >
                    {count.toString()} seats
                  </button>
                ))}
              </div>
            </div>

            <div className="seat-deck-selectors">
              {Array.from({ length: seatCount }, (_, i) => (
                <div key={i} className="form-group">
                  <label htmlFor={`seat-deck-${i.toString()}`}>
                    Seat {(i + 1).toString()} Deck
                  </label>
                  <select
                    id={`seat-deck-${i.toString()}`}
                    value={selectedDecks[i] ?? ''}
                    onChange={(e) => {
                      handleDeckChange(i, e.target.value);
                    }}
                    required
                  >
                    {decks.map((deck) => (
                      <option key={deck.slug} value={deck.slug}>
                        {deck.name} ({deck.cardCount.toString()} cards)
                      </option>
                    ))}
                  </select>
                </div>
              ))}
            </div>

            <div className="form-group">
              <label htmlFor="game-seed">Seed (optional)</label>
              <input
                id="game-seed"
                type="text"
                value={seed}
                onChange={(e) => {
                  setSeed(e.target.value);
                }}
                placeholder="Random"
                inputMode="numeric"
              />
            </div>

            <button
              type="submit"
              className="btn-start-game"
              data-sound="confirm"
              disabled={submitting}
            >
              {submitting ? (
                <>
                  <Spinner />
                  Starting game
                </>
              ) : (
                'Start Game'
              )}
            </button>
          </form>
        )}
      </div>
    </div>
  );
}

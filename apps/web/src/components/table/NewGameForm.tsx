import { useState } from 'react';
import { createGame } from '../../api';
import { Spinner } from '../CardImage';
import { ALL_FORMATS, FORMAT_LABELS, seatRange } from '../../formats';
import { useFormats } from '../../hooks/useFormats';
import type { FormatKey } from '../../generated/FormatKey';
import { sharedFormat } from '../start/deckChoices';
import { DeckTiles } from '../start/DeckTiles';
import { NoDecks, StartPanel } from '../start/StartPanel';
import { firstTwoDecks, useDeckEntries } from '../start/useDeckEntries';
import { useSavedDecks } from '../start/useSavedDecks';

const MOST_SEATS = 4;

const FROM_DECKS = 'decks';

interface NewGameFormProps {
  onGameStarted: (gameId: string) => void;
  errorMessage?: string | null;
}

export function NewGameForm({ onGameStarted, errorMessage }: NewGameFormProps) {
  const { decks, error: loadError } = useSavedDecks();
  const { entries, add, swap, remove, keepFirst } = useDeckEntries(firstTwoDecks(decks));
  const [format, setFormat] = useState<FormatKey | typeof FROM_DECKS>(FROM_DECKS);
  const formats = useFormats();
  const [seed, setSeed] = useState<string>('');
  const [submitting, setSubmitting] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  const decksFormat = sharedFormat(entries.map((e) => decks?.find((d) => d.slug === e.slug)));
  const gameFormat: FormatKey = format === FROM_DECKS ? decksFormat : format;
  const seatOptions = seatRange(formats?.find((f) => f.key === gameFormat)).filter(
    (n) => n <= MOST_SEATS,
  );
  const fewestSeats = seatOptions[0] ?? 2;
  const mostSeats = seatOptions[seatOptions.length - 1] ?? MOST_SEATS;

  const handleFormatChange = (next: FormatKey | typeof FROM_DECKS) => {
    setFormat(next);
    if (next === FROM_DECKS) return;
    const options = seatRange(formats?.find((f) => f.key === next)).filter((n) => n <= MOST_SEATS);
    keepFirst(options[options.length - 1] ?? MOST_SEATS);
  };

  const handleStart = async () => {
    setFormError(null);

    const trimmedSeed = seed.trim();
    const parsedSeed = trimmedSeed === '' ? null : Number(trimmedSeed);
    if (parsedSeed !== null && !(Number.isSafeInteger(parsedSeed) && parsedSeed >= 0)) {
      setFormError(
        `The seed must be a whole number from 0 to ${Number.MAX_SAFE_INTEGER.toString()}`,
      );
      return;
    }

    setSubmitting(true);
    try {
      const gameId = await createGame({
        deckSlugs: entries.map((e) => e.slug),
        seed: parsedSeed,
        config: null,
        ...(format === FROM_DECKS ? {} : { format }),
      });
      onGameStarted(gameId);
    } catch (err: unknown) {
      setFormError(err instanceof Error ? err.message : 'Failed to start game');
    } finally {
      setSubmitting(false);
    }
  };

  const error = formError ?? loadError;

  return (
    <div className="new-game-container">
      <div className="new-game-card">
        {errorMessage && <div className="notice-banner error">{errorMessage}</div>}
        {error && <div className="notice-banner error">{error}</div>}

        {decks === null ? (
          !loadError && (
            <div className="new-game-loading" role="status">
              <Spinner />
              Loading decks
            </div>
          )
        ) : decks.length === 0 ? (
          <NoDecks />
        ) : (
          <StartPanel
            startLabel="Start Game"
            startingLabel="Starting game"
            starting={submitting}
            canStart={entries.length >= fewestSeats && entries.length <= mostSeats}
            onStart={() => {
              void handleStart();
            }}
            more={
              <>
                <label>
                  Format
                  <select
                    value={format}
                    onChange={(e) => {
                      handleFormatChange(e.target.value as FormatKey | typeof FROM_DECKS);
                    }}
                  >
                    <option value={FROM_DECKS}>
                      Match the decks ({FORMAT_LABELS[decksFormat]})
                    </option>
                    {ALL_FORMATS.map((f) => (
                      <option key={f} value={f}>
                        {FORMAT_LABELS[f]}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  Seed
                  <input
                    type="text"
                    value={seed}
                    onChange={(e) => {
                      setSeed(e.target.value);
                    }}
                    placeholder="Random"
                    inputMode="numeric"
                  />
                </label>
              </>
            }
          >
            <DeckTiles
              decks={decks}
              entries={entries}
              maxDecks={mostSeats}
              onAdd={add}
              onSwap={swap}
              onRemove={remove}
            />
          </StartPanel>
        )}
      </div>
    </div>
  );
}

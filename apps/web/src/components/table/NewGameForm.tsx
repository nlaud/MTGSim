import { useEffect, useState } from 'react';
import type { SyntheticEvent } from 'react';
import { createGame, listDecks } from '../../api';
import { Spinner } from '../CardImage';
import { ALL_FORMATS, FORMAT_LABELS, defaultSeats, seatRange } from '../../formats';
import { useFormats } from '../../hooks/useFormats';
import type { FormatKey } from '../../generated/FormatKey';
import type { DeckSummary } from '../../generated/DeckSummary';
import { formatCards } from '../cardStackUtils';

/** The most seats the form offers, whatever a format allows: the table lays out four. */
const MOST_SEATS = 4;

/** The choice of the format picker that lets the decks decide. */
const FROM_DECKS = 'decks';

interface NewGameFormProps {
  onGameStarted: (gameId: string) => void;
  errorMessage?: string | null;
}

export function NewGameForm({ onGameStarted, errorMessage }: NewGameFormProps) {
  const [seatCount, setSeatCount] = useState<number>(2);
  const [decks, setDecks] = useState<DeckSummary[]>([]);
  const [selectedDecks, setSelectedDecks] = useState<string[]>(Array(MOST_SEATS).fill(''));
  const [format, setFormat] = useState<FormatKey | typeof FROM_DECKS>(FROM_DECKS);
  const formats = useFormats();
  const [seed, setSeed] = useState<string>('');
  const [loading, setLoading] = useState(true);
  const [submitting, setSubmitting] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  useEffect(() => {
    listDecks()
      .then((deckList) => {
        setDecks(deckList);
        if (deckList.length > 0) {
          setSelectedDecks(
            Array.from(
              { length: MOST_SEATS },
              (_, i) => deckList[i]?.slug ?? deckList[0]?.slug ?? '',
            ),
          );
        }
        setLoading(false);
      })
      .catch((err: unknown) => {
        setFormError(err instanceof Error ? err.message : 'Failed to load decks');
        setLoading(false);
      });
  }, []);

  const chosenDecks = selectedDecks
    .slice(0, seatCount)
    .map((slug) => decks.find((d) => d.slug === slug));
  // The format of the game: the one picked, or the one all the chosen decks share.
  const sharedFormat = chosenDecks[0]?.format;
  const decksFormat: FormatKey =
    sharedFormat !== undefined && chosenDecks.every((d) => d?.format === sharedFormat)
      ? sharedFormat
      : 'freeform';
  const gameFormat: FormatKey = format === FROM_DECKS ? decksFormat : format;
  const formatInfo = formats?.find((f) => f.key === gameFormat);
  const seatOptions = seatRange(formatInfo).filter((n) => n <= MOST_SEATS);
  const mixedDecks =
    format === FROM_DECKS &&
    decksFormat === 'freeform' &&
    !chosenDecks.every((d) => d?.format === 'freeform');

  const handleSeatCountChange = (count: number) => {
    setSeatCount(count);
  };

  const handleFormatChange = (next: FormatKey | typeof FROM_DECKS) => {
    setFormat(next);
    if (next === FROM_DECKS) return;
    // Each seat takes a different deck of the format when there are enough, so a Commander game
    // does not start with a Modern deck in a seat.
    const fitting = decks.filter((d) => d.format === next).map((d) => d.slug);
    if (fitting.length > 0) {
      setSelectedDecks((current) => {
        // Seats that already hold a fitting deck keep it; the others take the fitting decks no
        // seat holds yet, then start over.
        const unused = fitting.filter((slug) => !current.includes(slug));
        const spare = [...unused, ...fitting];
        return current.map((slug) => (fitting.includes(slug) ? slug : (spare.shift() ?? slug)));
      });
    }
    // Commander and Brawl are played by four, other formats keep a seat count they allow.
    const options = seatRange(formats?.find((f) => f.key === next)).filter((n) => n <= MOST_SEATS);
    const wanted = defaultSeats(next);
    setSeatCount((current) =>
      wanted > 2 && options.includes(wanted)
        ? wanted
        : options.includes(current)
          ? current
          : (options[0] ?? current),
    );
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
        ...(format === FROM_DECKS ? {} : { format }),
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
              <label htmlFor="game-format">Format</label>
              <select
                id="game-format"
                value={format}
                onChange={(e) => {
                  handleFormatChange(e.target.value as FormatKey | typeof FROM_DECKS);
                }}
              >
                <option value={FROM_DECKS}>Match the decks</option>
                {ALL_FORMATS.map((f) => (
                  <option key={f} value={f}>
                    {FORMAT_LABELS[f]}
                  </option>
                ))}
              </select>
              <p className="form-hint" role="status">
                {mixedDecks
                  ? 'These decks are for different formats, so the game uses Freeform rules.'
                  : `${format === FROM_DECKS ? 'The decks are for ' : ''}${FORMAT_LABELS[gameFormat]}${
                      formatInfo
                        ? `: ${formatInfo.startingLife.toString()} life${formatInfo.deck.commander ? ', commanders start in the command zone' : ''}`
                        : ''
                    }.`}
              </p>
            </div>

            <div className="form-group">
              <label>Number of Seats</label>
              <div className="seat-buttons">
                {seatOptions.map((count) => (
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
                        {deck.name} ({formatCards(deck.cardCount)})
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

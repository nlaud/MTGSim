import { useEffect, useId, useRef, useState } from 'react';
import { listDecks, startRun } from '../api';
import { ALL_FORMATS, FORMAT_LABELS } from '../formats';
import type { DeckSummary } from '../generated/DeckSummary';
import type { FormatKey } from '../generated/FormatKey';
import './replayBrowser.css';

/** The built-in bots, in the order the menu lists them. */
const BOTS = ['heuristic', 'search', 'random'] as const;
type BotName = (typeof BOTS)[number];

const BOT_LABELS: Record<BotName, string> = {
  heuristic: 'Heuristic',
  search: 'Search',
  random: 'Random',
};

type KeepChoice = 'all' | 'sample' | 'none';

/** One deck of the run with its bot. A deck added twice plays mirror games. */
interface Entrant {
  id: number;
  slug: string;
  bot: BotName;
}

interface NewRunFormProps {
  onStarted: (name: string) => void;
}

/** A run name from the date and time, such as `run-2026-11-28-0930`. */
function defaultRunName(now: Date): string {
  const two = (n: number) => n.toString().padStart(2, '0');
  return `run-${now.getFullYear().toString()}-${two(now.getMonth() + 1)}-${two(now.getDate())}-${two(now.getHours())}${two(now.getMinutes())}`;
}

/** What the chosen decks do with the seats, or why they cannot fill them. */
function seatingHint(
  decks: number,
  seats: number,
  mirrors: boolean,
): { text: string; ok: boolean; warn?: boolean } {
  const hint = fillHint(decks, seats);
  return mirrors && hint.ok
    ? { ...hint, text: `${hint.text} A deck added twice plays mirror games.` }
    : hint;
}

function fillHint(decks: number, seats: number): { text: string; ok: boolean; warn?: boolean } {
  if (decks === 0) return { text: 'Add the decks to play.', ok: false };
  if (decks === 1) return { text: 'Every seat plays this deck.', ok: true };
  if (decks === seats) {
    return { text: `Every game seats these ${decks.toString()} decks.`, ok: true };
  }
  if (decks > seats) {
    return {
      text: `Every group of ${seats.toString()} of the ${decks.toString()} decks plays in turn.`,
      ok: true,
    };
  }
  return {
    text: `${decks.toString()} decks cannot fill ${seats.toString()} seats: add ${(seats - decks).toString()} more, or play one deck in every seat.`,
    ok: false,
    warn: true,
  };
}

function wholeNumber(text: string, min: number): number | null {
  if (!/^\d+$/.test(text.trim())) return null;
  const n = Number(text);
  return Number.isSafeInteger(n) && n >= min ? n : null;
}

/** Starts a run of the simulator on the server. */
export function NewRunForm({ onStarted }: NewRunFormProps) {
  const id = useId();
  const [decks, setDecks] = useState<DeckSummary[] | null>(null);
  const [decksError, setDecksError] = useState<string | null>(null);
  const [entrants, setEntrants] = useState<Entrant[]>([]);
  const nextEntrant = useRef(0);
  const [name, setName] = useState(() => defaultRunName(new Date()));
  const [players, setPlayers] = useState(2);
  const [games, setGames] = useState('1000');
  const [seed, setSeed] = useState('1');
  const [format, setFormat] = useState<FormatKey>('freeform');
  const [keep, setKeep] = useState<KeepChoice>('all');
  const [sample, setSample] = useState('100');
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    listDecks().then(
      (list) => {
        if (!cancelled) setDecks(list);
      },
      (err: unknown) => {
        if (!cancelled) setDecksError(err instanceof Error ? err.message : 'Failed to list decks');
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  const deckName = (slug: string) => decks?.find((d) => d.slug === slug)?.name ?? slug;
  // A deck added more than once is numbered, so each copy has its own name.
  const entrantName = (index: number) => {
    const slug = entrants[index]?.slug ?? '';
    const copies = entrants.filter((e) => e.slug === slug).length;
    if (copies < 2) return deckName(slug);
    const copy = entrants.slice(0, index + 1).filter((e) => e.slug === slug).length;
    return `${deckName(slug)} (${copy.toString()})`;
  };
  const mirrors = new Set(entrants.map((e) => e.slug)).size < entrants.length;
  const hint = seatingHint(entrants.length, players, mirrors);
  const gameCount = wholeNumber(games, 1);
  const seedValue = wholeNumber(seed, 0);
  const sampleCount = wholeNumber(sample, 1);
  const keepText =
    keep === 'sample' ? (sampleCount === null ? null : `sample:${sampleCount.toString()}`) : keep;
  const canStart =
    !starting &&
    hint.ok &&
    name.trim() !== '' &&
    gameCount !== null &&
    seedValue !== null &&
    keepText !== null;

  const start = async () => {
    if (!canStart) return;
    setStarting(true);
    setError(null);
    const runName = name.trim();
    try {
      await startRun({
        name: runName,
        decks: entrants.map((e) => e.slug),
        bots: entrants.map((e) => e.bot),
        players,
        format,
        games: gameCount,
        seed: seedValue,
        keep: keepText,
      });
      onStarted(runName);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to start the run');
      setStarting(false);
    }
  };

  return (
    <section className="new-run" aria-label="Start a run">
      <h2>Start a run</h2>
      <form
        className="new-run-panel"
        onSubmit={(e) => {
          e.preventDefault();
          void start();
        }}
      >
        <div className="new-run-decks">
          <span className="field-label" id={`${id}-decks`}>
            Decks and bots
          </span>
          {decksError && <div className="replay-error">{decksError}</div>}
          {entrants.length > 0 && (
            <ul className="entrant-list" aria-labelledby={`${id}-decks`}>
              {entrants.map((entrant, i) => (
                <li key={entrant.id} className="entrant-row" data-deck={entrant.slug}>
                  <span className="entrant-name">{entrantName(i)}</span>
                  <select
                    value={entrant.bot}
                    aria-label={`Bot for ${entrantName(i)}`}
                    onChange={(e) => {
                      const bot = e.target.value as BotName;
                      setEntrants((list) => list.map((x, j) => (j === i ? { ...x, bot } : x)));
                    }}
                  >
                    {BOTS.map((b) => (
                      <option key={b} value={b}>
                        {BOT_LABELS[b]}
                      </option>
                    ))}
                  </select>
                  <button
                    type="button"
                    className="replay-btn"
                    aria-label={`Remove ${entrantName(i)}`}
                    onClick={() => {
                      setEntrants((list) => list.filter((_, j) => j !== i));
                    }}
                  >
                    Remove
                  </button>
                </li>
              ))}
            </ul>
          )}
          <select
            className="add-deck-select"
            value=""
            aria-label="Add a deck"
            disabled={decks === null || decks.length === 0}
            onChange={(e) => {
              const slug = e.target.value;
              if (!slug) return;
              const id = nextEntrant.current++;
              setEntrants((list) => [...list, { id, slug, bot: 'heuristic' }]);
            }}
          >
            <option value="">
              {decks === null
                ? 'Loading decks...'
                : decks.length === 0
                  ? 'No saved decks yet'
                  : 'Add a deck...'}
            </option>
            {(decks ?? []).map((d) => (
              <option key={d.slug} value={d.slug}>
                {d.name}
              </option>
            ))}
          </select>
        </div>

        <div className="new-run-fields">
          <label className="field name-field">
            <span className="field-label">Name</span>
            <input
              value={name}
              maxLength={200}
              onChange={(e) => {
                setName(e.target.value);
              }}
              aria-label="Run name"
            />
          </label>
          <label className="field">
            <span className="field-label">Seats</span>
            <select
              value={players}
              onChange={(e) => {
                setPlayers(Number(e.target.value));
              }}
              aria-label="Seats"
            >
              {[2, 3, 4].map((n) => (
                <option key={n} value={n}>
                  {n}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span className="field-label">Games</span>
            <input
              className="number-field"
              inputMode="numeric"
              value={games}
              aria-invalid={gameCount === null}
              onChange={(e) => {
                setGames(e.target.value);
              }}
              aria-label="Games"
            />
          </label>
          <label className="field">
            <span className="field-label">Seed</span>
            <input
              className="number-field"
              inputMode="numeric"
              value={seed}
              aria-invalid={seedValue === null}
              onChange={(e) => {
                setSeed(e.target.value);
              }}
              aria-label="Seed"
            />
          </label>
          <label className="field">
            <span className="field-label">Format</span>
            <select
              value={format}
              onChange={(e) => {
                setFormat(e.target.value as FormatKey);
              }}
              aria-label="Format"
            >
              {ALL_FORMATS.map((f) => (
                <option key={f} value={f}>
                  {FORMAT_LABELS[f]}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span className="field-label">Replays</span>
            <select
              value={keep}
              onChange={(e) => {
                setKeep(e.target.value as KeepChoice);
              }}
              aria-label="Replays to keep"
            >
              <option value="all">Keep all</option>
              <option value="sample">Keep a sample</option>
              <option value="none">Keep none</option>
            </select>
          </label>
          {keep === 'sample' && (
            <label className="field">
              <span className="field-label">Sample</span>
              <input
                className="number-field"
                inputMode="numeric"
                value={sample}
                aria-invalid={sampleCount === null}
                onChange={(e) => {
                  setSample(e.target.value);
                }}
                aria-label="Games in the sample"
              />
            </label>
          )}
        </div>

        <div className="new-run-footer">
          <span className={hint.warn ? 'new-run-hint warn' : 'new-run-hint'}>{hint.text}</span>
          <button type="submit" className="btn2 pri" disabled={!canStart}>
            {starting ? 'Starting...' : 'Start run'}
          </button>
        </div>
        {error && <div className="replay-error">{error}</div>}
      </form>
    </section>
  );
}

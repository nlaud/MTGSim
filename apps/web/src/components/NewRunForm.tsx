import { useState } from 'react';
import { startRun } from '../api';
import { ALL_FORMATS, FORMAT_LABELS, seatRange } from '../formats';
import { useFormats } from '../hooks/useFormats';
import { Spinner } from './CardImage';
import type { FormatKey } from '../generated/FormatKey';
import { sharedFormat } from './start/deckChoices';
import { DeckTiles } from './start/DeckTiles';
import { NoDecks, StartPanel } from './start/StartPanel';
import { firstTwoDecks, useDeckEntries } from './start/useDeckEntries';
import { useSavedDecks } from './start/useSavedDecks';

const BOTS = ['heuristic', 'search', 'random'] as const;
type BotName = (typeof BOTS)[number];

const BOT_LABELS: Record<BotName, string> = {
  heuristic: 'Heuristic',
  search: 'Search',
  random: 'Random',
};

type KeepChoice = 'all' | 'sample' | 'none';

const FROM_DECKS = 'decks';

interface NewRunFormProps {
  onStarted: (name: string) => void;
}

function defaultRunName(now: Date): string {
  const two = (n: number) => n.toString().padStart(2, '0');
  return `run-${now.getFullYear().toString()}-${two(now.getMonth() + 1)}-${two(now.getDate())}-${two(now.getHours())}${two(now.getMinutes())}`;
}

function wholeNumber(text: string, min: number): number | null {
  if (!/^\d+$/.test(text.trim())) return null;
  const n = Number(text);
  return Number.isSafeInteger(n) && n >= min ? n : null;
}

export function NewRunForm({ onStarted }: NewRunFormProps) {
  const { decks, error: decksError } = useSavedDecks();
  const { entries, add, swap, remove } = useDeckEntries(firstTwoDecks(decks));
  const [bots, setBots] = useState<Record<number, BotName>>({});
  const [name, setName] = useState(() => defaultRunName(new Date()));
  const [seatChoice, setSeatChoice] = useState<typeof FROM_DECKS | number>(FROM_DECKS);
  const [games, setGames] = useState('1000');
  const [seed, setSeed] = useState('1');
  const [format, setFormat] = useState<FormatKey | typeof FROM_DECKS>(FROM_DECKS);
  const formats = useFormats();
  const [keep, setKeep] = useState<KeepChoice>('all');
  const [sample, setSample] = useState('100');
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const decksFormat = sharedFormat(entries.map((e) => decks?.find((d) => d.slug === e.slug)));
  const runFormat: FormatKey = format === FROM_DECKS ? decksFormat : format;
  const seatOptions = seatRange(formats?.find((f) => f.key === runFormat));
  const fewest = seatOptions[0] ?? 2;
  const most = seatOptions[seatOptions.length - 1] ?? 4;
  const explicitSeats =
    typeof seatChoice === 'number' && seatOptions.includes(seatChoice) ? seatChoice : null;
  const players = explicitSeats ?? Math.min(Math.max(entries.length, fewest), most);
  const cannotFill = entries.length > 1 && entries.length < players;
  const gameCount = wholeNumber(games, 1);
  const seedValue = wholeNumber(seed, 0);
  const sampleCount = wholeNumber(sample, 1);
  const keepText =
    keep === 'sample' ? (sampleCount === null ? null : `sample:${sampleCount.toString()}`) : keep;
  const canStart =
    !starting &&
    entries.length > 0 &&
    !cannotFill &&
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
        decks: entries.map((e) => e.slug),
        bots: entries.map((e) => bots[e.id] ?? 'heuristic'),
        players,
        format: runFormat,
        games: gameCount,
        seed: seedValue,
        keep: keepText,
      });
      onStarted(runName);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to start the run');
    } finally {
      setStarting(false);
    }
  };

  if (decks === null && !decksError) {
    return (
      <div className="new-game-loading" role="status">
        <Spinner />
        Loading decks
      </div>
    );
  }
  if (decks?.length === 0) return <NoDecks />;

  return (
    <>
      {(error ?? decksError) && <div className="notice-banner error">{error ?? decksError}</div>}
      <StartPanel
        startLabel="Start run"
        startingLabel="Starting"
        starting={starting}
        canStart={canStart}
        onStart={() => {
          void start();
        }}
        beforeStart={
          <>
            {cannotFill && (
              <p className="start-warn">
                {entries.length.toString()} decks cannot fill {players.toString()} seats
              </p>
            )}
            <label className="start-games">
              Games
              <input
                inputMode="numeric"
                value={games}
                aria-invalid={gameCount === null}
                onChange={(e) => {
                  setGames(e.target.value);
                }}
              />
            </label>
          </>
        }
        more={
          <>
            <label className="wide">
              Run name
              <input
                value={name}
                maxLength={200}
                onChange={(e) => {
                  setName(e.target.value);
                }}
              />
            </label>
            <label>
              Seats
              <select
                value={explicitSeats ?? FROM_DECKS}
                onChange={(e) => {
                  setSeatChoice(
                    e.target.value === FROM_DECKS ? FROM_DECKS : Number(e.target.value),
                  );
                }}
              >
                <option value={FROM_DECKS}>Match the decks</option>
                {seatOptions.map((n) => (
                  <option key={n} value={n}>
                    {n}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Format
              <select
                value={format}
                onChange={(e) => {
                  setFormat(e.target.value as FormatKey | typeof FROM_DECKS);
                }}
              >
                <option value={FROM_DECKS}>Match the decks ({FORMAT_LABELS[decksFormat]})</option>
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
                inputMode="numeric"
                value={seed}
                aria-invalid={seedValue === null}
                onChange={(e) => {
                  setSeed(e.target.value);
                }}
              />
            </label>
            <label>
              Replays
              <select
                value={keep}
                onChange={(e) => {
                  setKeep(e.target.value as KeepChoice);
                }}
              >
                <option value="all">Keep all</option>
                <option value="sample">Keep a sample</option>
                <option value="none">Keep none</option>
              </select>
            </label>
            {keep === 'sample' && (
              <label>
                Sample
                <input
                  inputMode="numeric"
                  value={sample}
                  aria-invalid={sampleCount === null}
                  onChange={(e) => {
                    setSample(e.target.value);
                  }}
                />
              </label>
            )}
          </>
        }
      >
        <DeckTiles
          decks={decks ?? []}
          entries={entries}
          maxDecks={Number.POSITIVE_INFINITY}
          onAdd={add}
          onSwap={swap}
          onRemove={remove}
          renderExtra={(entry, label) => (
            <select
              className="deck-tile-extra"
              value={bots[entry.id] ?? 'heuristic'}
              aria-label={`Bot for ${label}`}
              onChange={(e) => {
                const bot = e.target.value as BotName;
                setBots((current) => ({ ...current, [entry.id]: bot }));
              }}
            >
              {BOTS.map((b) => (
                <option key={b} value={b}>
                  {BOT_LABELS[b]}
                </option>
              ))}
            </select>
          )}
        />
      </StartPanel>
    </>
  );
}

import { useEffect, useMemo, useState } from 'react';
import {
  NO_GAME_FILTERS,
  fetchGames,
  fetchPackInfo,
  type GameFilters,
  type GameSource,
} from '../api';
import type { GameListEntry } from '../generated/GameListEntry';
import type { GamePage } from '../generated/GamePage';
import type { PackInfo } from '../generated/PackInfo';
import './replayBrowser.css';

const PAGE_SIZE = 50;
const FILTER_DELAY_MS = 200;

interface GameBrowserProps {
  source: GameSource;
  /** Label of the button that leaves the list. */
  closeLabel: string;
  onClose: () => void;
  onOpen: (game: number) => void;
  /** A game is being opened: the rows wait. */
  busy?: boolean;
}

function ordinal(place: number): string {
  if (place === 1) return '1st';
  if (place === 2) return '2nd';
  if (place === 3) return '3rd';
  return `${place.toString()}th`;
}

function formatCount(n: number): string {
  return n.toLocaleString('en-US');
}

/** The seat that won, when exactly one seat has the first place. */
function soleWinner(placements: number[]): number | null {
  const winners = placements.flatMap((p, seat) => (p === 1 ? [seat] : []));
  return winners.length === 1 ? (winners[0] ?? null) : null;
}

/** The name of a deck of the run's deck table, numbered when the pack has no names. */
function deckLabel(deckNames: string[], deck: number): string {
  const name = deckNames[deck];
  return name !== undefined && name !== '' ? name : `Deck ${(deck + 1).toString()}`;
}

function SeatCell({
  game,
  seat,
  isWinner,
  deckSizes,
  deckNames,
}: {
  game: GameListEntry;
  seat: number;
  isWinner: boolean;
  deckSizes: number[];
  deckNames: string[];
}) {
  if (seat >= game.decks.length) {
    return (
      <td className="seat-cell empty" aria-label="No seat">
        -
      </td>
    );
  }
  const deck = game.decks[seat];
  const place = game.placements[seat];
  const cards = deck === undefined ? undefined : deckSizes[deck];
  return (
    <td className={isWinner ? 'seat-cell winner' : 'seat-cell'} data-seat={seat}>
      <span className="seat-deck" title={cards === undefined ? '' : `${cards.toString()} cards`}>
        {deck === undefined ? 'Deck ?' : deckLabel(deckNames, deck)}
      </span>
      <span className="seat-bot">{game.bots[seat] ?? ''}</span>
      {place !== undefined && (
        <span className={isWinner ? 'place-badge winner' : 'place-badge'}>{ordinal(place)}</span>
      )}
    </td>
  );
}

/** The paged, filtered list of the games of one run or uploaded pack. */
export function GameBrowser({
  source,
  closeLabel,
  onClose,
  onOpen,
  busy = false,
}: GameBrowserProps) {
  const [info, setInfo] = useState<PackInfo | null>(null);
  const [infoError, setInfoError] = useState<string | null>(null);
  const [filters, setFilters] = useState<GameFilters>(NO_GAME_FILTERS);
  const [offset, setOffset] = useState(0);
  const [page, setPage] = useState<{ key: string; data: GamePage } | null>(null);
  const [pageError, setPageError] = useState<string | null>(null);

  const sourceKey = source.kind === 'run' ? `run:${source.name}` : `pack:${source.id}`;
  const queryKey = JSON.stringify([sourceKey, filters, offset]);

  useEffect(() => {
    let cancelled = false;
    fetchPackInfo(source).then(
      (loaded) => {
        if (!cancelled) setInfo(loaded);
      },
      (err: unknown) => {
        if (!cancelled) setInfoError(err instanceof Error ? err.message : 'Failed to open the run');
      },
    );
    return () => {
      cancelled = true;
    };
  }, [source]);

  useEffect(() => {
    const controller = new AbortController();
    const timer = window.setTimeout(() => {
      fetchGames(source, filters, offset, PAGE_SIZE, controller.signal).then(
        (data) => {
          setPage({ key: queryKey, data });
          setPageError(null);
        },
        (err: unknown) => {
          if (controller.signal.aborted) return;
          setPageError(err instanceof Error ? err.message : 'Failed to list games');
        },
      );
    }, FILTER_DELAY_MS);
    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
  }, [source, filters, offset, queryKey]);

  // The columns of the widest game: a pack has one seat count, but a file may mix them.
  const seats = Math.max(
    info?.playerCount ?? 2,
    ...(page?.data.games.map((g) => g.placements.length) ?? []),
  );
  const loading = page?.key !== queryKey && pageError === null;
  const total = page?.data.total ?? 0;
  const games = useMemo(() => page?.data.games ?? [], [page]);
  const first = total === 0 ? 0 : offset + 1;
  const last = Math.min(total, offset + games.length);
  const filtered = JSON.stringify(filters) !== JSON.stringify(NO_GAME_FILTERS);

  function change(next: Partial<GameFilters>) {
    setFilters((f) => ({ ...f, ...next }));
    setOffset(0);
  }

  const title = source.kind === 'run' ? source.name : 'Uploaded pack';

  return (
    <div className="replay-browser" role="region" aria-label="Games">
      <div className="browser-head">
        <button type="button" className="replay-btn browser-back" onClick={onClose}>
          {closeLabel}
        </button>
        <div className="browser-title">
          <h2>{title}</h2>
          {info && (
            <p>
              {formatCount(info.gameCount)} kept games, {info.playerCount} seats,{' '}
              {info.deckSizes.length} {info.deckSizes.length === 1 ? 'deck' : 'decks'}, bots{' '}
              {info.botNames.join(', ')}
            </p>
          )}
        </div>
      </div>

      {info?.truncated && (
        <div className="replay-notice" role="status">
          This pack was cut short: {info.truncationReason ?? 'its index is missing'}. The games
          found are listed.
        </div>
      )}
      {infoError && <div className="replay-error">{infoError}</div>}

      <div className="browser-filters" role="group" aria-label="Game filters">
        <label>
          <span>Winner</span>
          <select
            value={filters.winner}
            onChange={(e) => {
              change({ winner: e.target.value });
            }}
            aria-label="Winner"
          >
            <option value="">Any</option>
            {Array.from({ length: seats }, (_, i) => (
              <option key={i} value={i.toString()}>
                Seat {i + 1}
              </option>
            ))}
            <option value="none">No single winner</option>
          </select>
        </label>
        <label>
          <span>Deck</span>
          <select
            value={filters.deck}
            onChange={(e) => {
              change({ deck: e.target.value });
            }}
            aria-label="Deck"
          >
            <option value="">Any</option>
            {(info?.deckSizes ?? []).map((_, i) => (
              <option key={i} value={i.toString()}>
                {deckLabel(info?.deckNames ?? [], i)}
              </option>
            ))}
          </select>
        </label>
        <label>
          <span>Turns</span>
          <input
            type="number"
            min={0}
            placeholder="min"
            value={filters.turnsMin}
            onChange={(e) => {
              change({ turnsMin: e.target.value });
            }}
            aria-label="Turns at least"
          />
        </label>
        <label>
          <span aria-hidden="true">to</span>
          <input
            type="number"
            min={0}
            placeholder="max"
            value={filters.turnsMax}
            onChange={(e) => {
              change({ turnsMax: e.target.value });
            }}
            aria-label="Turns at most"
          />
        </label>
        <label>
          <span>Ended</span>
          <select
            value={filters.capped}
            onChange={(e) => {
              change({ capped: e.target.value });
            }}
            aria-label="Capped"
          >
            <option value="">Any</option>
            <option value="true">At the turn cap</option>
            <option value="false">Finished</option>
          </select>
        </label>
        <button
          type="button"
          className="replay-btn"
          disabled={!filtered}
          onClick={() => {
            setFilters(NO_GAME_FILTERS);
            setOffset(0);
          }}
        >
          Clear filters
        </button>
      </div>

      {pageError && <div className="replay-error">{pageError}</div>}

      <div className={loading ? 'browser-table-wrap loading' : 'browser-table-wrap'}>
        <table className="browser-table" aria-label="Games of the run">
          <thead>
            <tr>
              <th className="num">Game</th>
              {Array.from({ length: seats }, (_, i) => (
                <th key={i}>Seat {i + 1}</th>
              ))}
              <th className="num">Turns</th>
              <th className="num">Mulligans</th>
              <th>Notes</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {games.map((game) => {
              const winner = soleWinner(game.placements);
              return (
                <tr
                  key={game.game}
                  data-game={game.game}
                  className={busy ? 'busy' : undefined}
                  onClick={() => {
                    if (!busy) onOpen(game.game);
                  }}
                >
                  <td className="num">#{game.game}</td>
                  {Array.from({ length: seats }, (_, seat) => (
                    <SeatCell
                      key={seat}
                      game={game}
                      seat={seat}
                      isWinner={winner === seat}
                      deckSizes={info?.deckSizes ?? []}
                      deckNames={info?.deckNames ?? []}
                    />
                  ))}
                  <td className="num">{game.turns}</td>
                  <td className="num" title="Mulligans by seat">
                    {game.mulligans.join(' / ')}
                  </td>
                  <td className="notes">
                    {game.capped && <span className="note-badge">Turn cap</span>}
                    {game.engineError && <span className="note-badge error">Engine error</span>}
                    {winner === null && !game.capped && !game.engineError && (
                      <span className="note-badge">No single winner</span>
                    )}
                  </td>
                  <td className="open-cell">
                    <button
                      type="button"
                      className="replay-btn"
                      disabled={busy}
                      onClick={(e) => {
                        e.stopPropagation();
                        onOpen(game.game);
                      }}
                      aria-label={`Open game ${game.game.toString()}`}
                    >
                      Open
                    </button>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
        {!loading && games.length === 0 && !pageError && (
          <div className="browser-empty">No games match these filters.</div>
        )}
      </div>

      <div className="browser-pager">
        <span className="pager-count" aria-live="polite">
          {total === 0
            ? '0 games'
            : `${formatCount(first)} - ${formatCount(last)} of ${formatCount(total)} games`}
        </span>
        <button
          type="button"
          className="replay-btn"
          disabled={offset === 0}
          onClick={() => {
            setOffset(Math.max(0, offset - PAGE_SIZE));
          }}
        >
          Previous
        </button>
        <button
          type="button"
          className="replay-btn"
          disabled={offset + PAGE_SIZE >= total}
          onClick={() => {
            setOffset(offset + PAGE_SIZE);
          }}
        >
          Next
        </button>
      </div>
    </div>
  );
}

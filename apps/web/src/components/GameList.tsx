import { useEffect, useMemo, useState } from 'react';
import { NO_GAME_FILTERS, fetchGames, type GameFilters, type GameSource } from '../api';
import type { GameListEntry } from '../generated/GameListEntry';
import type { GamePage } from '../generated/GamePage';
import type { PackInfo } from '../generated/PackInfo';
import { deckLabel, formatCount, ordinal } from './runFormat';
import './replayBrowser.css';
import { formatCards } from './cardStackUtils';

const PAGE_SIZE = 50;
const FILTER_DELAY_MS = 200;

interface GameListProps {
  source: GameSource;
  /** The header of the run or pack, once it loaded. */
  info: PackInfo | null;
  filters: GameFilters;
  onFiltersChange: (filters: GameFilters) => void;
  onOpen: (game: number) => void;
  /** A game is being opened: the rows wait. */
  busy?: boolean;
}

/** The seat that won, when exactly one seat has the first place. */
function soleWinner(placements: number[]): number | null {
  const winners = placements.flatMap((p, seat) => (p === 1 ? [seat] : []));
  return winners.length === 1 ? (winners[0] ?? null) : null;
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
      <span className="seat-deck" title={cards === undefined ? '' : formatCards(cards)}>
        {deck === undefined ? 'Deck ?' : deckLabel(deckNames, deck)}
      </span>
      <span className="seat-bot">{game.bots[seat] ?? ''}</span>
      {place !== undefined && (
        <span className={isWinner ? 'place winner' : 'place'}>{ordinal(place)}</span>
      )}
    </td>
  );
}

/** The filters, the paged table and the pager of the games of one run or uploaded pack. */
export function GameList({
  source,
  info,
  filters,
  onFiltersChange,
  onOpen,
  busy = false,
}: GameListProps) {
  const sourceKey = source.kind === 'run' ? `run:${source.name}` : `pack:${source.id}`;
  const filtersKey = JSON.stringify([sourceKey, filters]);
  // The page offset belongs to one source and filter set: other filters start at the first page.
  const [position, setPosition] = useState({ filtersKey, offset: 0 });
  const offset = position.filtersKey === filtersKey ? position.offset : 0;
  const setOffset = (next: number) => {
    setPosition({ filtersKey, offset: next });
  };
  const [page, setPage] = useState<{ key: string; data: GamePage } | null>(null);
  const [pageError, setPageError] = useState<string | null>(null);
  const queryKey = JSON.stringify([filtersKey, offset]);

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
    onFiltersChange({ ...filters, ...next });
  }

  return (
    <>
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
              change({ deck: e.target.value, vs: e.target.value === '' ? '' : filters.vs });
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
        {filters.deck !== '' && (
          <label>
            <span>Against</span>
            <select
              value={filters.vs}
              onChange={(e) => {
                change({ vs: e.target.value });
              }}
              aria-label="Against"
            >
              <option value="">Any</option>
              {(info?.deckSizes ?? []).map((_, i) => (
                <option key={i} value={i.toString()}>
                  {deckLabel(info?.deckNames ?? [], i)}
                </option>
              ))}
            </select>
          </label>
        )}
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
          className="text-btn"
          disabled={!filtered}
          onClick={() => {
            onFiltersChange(NO_GAME_FILTERS);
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
                    {game.capped && <span className="note">Turn cap</span>}
                    {game.engineError && <span className="note error">Engine error</span>}
                    {winner === null && !game.capped && !game.engineError && (
                      <span className="note">No single winner</span>
                    )}
                  </td>
                  <td className="open-cell">
                    <button
                      type="button"
                      className="text-btn"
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
          className="text-btn"
          disabled={offset === 0}
          onClick={() => {
            setOffset(Math.max(0, offset - PAGE_SIZE));
          }}
        >
          Previous
        </button>
        <button
          type="button"
          className="text-btn"
          disabled={offset + PAGE_SIZE >= total}
          onClick={() => {
            setOffset(offset + PAGE_SIZE);
          }}
        >
          Next
        </button>
      </div>
    </>
  );
}

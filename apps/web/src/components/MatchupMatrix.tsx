import { useState } from 'react';
import type { MatchupRow } from '../generated/MatchupRow';
import type { Matrix } from '../generated/Matrix';
import {
  heatColor,
  intervalText,
  pairTileOf,
  plusMinus,
  tileOf,
  wilsonInterval,
} from './chartMath';
import type { ChartDeck } from './ChartDeck';
import { formatPercent } from './runFormat';

interface MatchupMatrixProps {
  decks: ChartDeck[];
  matchups: MatchupRow[];
  /** The conditional win rates. Null or without wins in a run saved before they were counted. */
  matrix: Matrix | null;
  players: number;
  onShowGames: (deck: string, vs: string) => void;
}

function Label({ deck, dim }: { deck: ChartDeck; dim: boolean }) {
  return (
    <span className={dim ? 'matrix-label dim' : 'matrix-label'}>
      <i className="swatch" style={{ background: deck.color }} />
      <span className="matrix-name">{deck.name}</span>
    </span>
  );
}

export function MatchupMatrix({
  decks,
  matchups,
  matrix,
  players,
  onShowGames,
}: MatchupMatrixProps) {
  const counted = matrix !== null && matrix.wins.length > 0 ? matrix : null;
  const legacy = counted === null;
  const [active, setActive] = useState<{ row: string; column: string } | null>(null);
  return (
    <div className="matchups">
      <div className="chart-head">
        <h3>Matchups</h3>
      </div>
      {legacy && (
        <p className="matrix-note">
          This run was saved before the matrix counted games with the column deck as an opponent.
          Its tiles show the old record of each pair of seats. Run it again for the new matrix.
        </p>
      )}
      <div className="matrix-scroll">
        <table className="matrix" style={{ width: `${(224 + decks.length * 112).toString()}px` }}>
          <thead>
            <tr>
              <td className="matrix-corner">
                <span>Win rate of the row deck ↓</span>
                <span>with the column deck as an opponent →</span>
              </td>
              {decks.map((c) => (
                <th key={c.stats.label} scope="col" title={c.name}>
                  <Label deck={c} dim={active !== null && active.column !== c.stats.label} />
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {decks.map((r) => (
              <tr key={r.stats.label}>
                <th scope="row" title={r.name}>
                  <Label deck={r} dim={active !== null && active.row !== r.stats.label} />
                </th>
                {decks.map((c) => {
                  const dim =
                    active !== null &&
                    active.row !== r.stats.label &&
                    active.column !== c.stats.label;
                  const cellClass = dim ? 'matrix-cell dim' : 'matrix-cell';
                  const mirror = r.stats.label === c.stats.label;
                  const tile = counted
                    ? tileOf(counted, r.stats.label, c.stats.label)
                    : pairTileOf(matchups, r.stats.label, c.stats.label);
                  if (!tile) {
                    return (
                      <td key={c.stats.label} className={cellClass}>
                        <div className="matrix-tile muted">-</div>
                      </td>
                    );
                  }
                  const show = () => {
                    setActive({ row: r.stats.label, column: c.stats.label });
                  };
                  const hide = () => {
                    setActive(null);
                  };
                  const rate = tile.wins / tile.games;
                  const interval = wilsonInterval(tile.wins, tile.games);
                  const opponent = mirror ? 'another copy of itself' : c.name;
                  const title = legacy
                    ? `${r.name} against ${opponent}: won ${tile.wins.toString()} of ${tile.games.toString()} pairs of seats. ${intervalText(interval)}.`
                    : `${r.name} won ${tile.wins.toString()} of ${tile.games.toString()} games with ${opponent} as an opponent. ${intervalText(interval)}.`;
                  const muted = legacy ? 'matrix-tile muted' : 'matrix-tile';
                  return (
                    <td key={c.stats.label} className={cellClass}>
                      <button
                        type="button"
                        className={muted}
                        style={legacy ? undefined : { background: heatColor(rate, players) }}
                        title={title}
                        aria-label={`${r.name} with ${opponent} as an opponent: ${formatPercent(rate)}, ${plusMinus(rate, interval)}`}
                        data-matchup={`${r.stats.label}|${c.stats.label}`}
                        onPointerEnter={show}
                        onFocus={show}
                        onPointerLeave={hide}
                        onBlur={hide}
                        onClick={() => {
                          onShowGames(r.stats.deck, c.stats.deck);
                        }}
                      >
                        <span className="tile-rate">{formatPercent(rate)}</span>
                        <span className="tile-interval">{plusMinus(rate, interval)}</span>
                      </button>
                    </td>
                  );
                })}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

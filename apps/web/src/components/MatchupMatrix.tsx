import type { MatchupRow } from '../generated/MatchupRow';
import { heatColor, intervalText, plusMinus, tileOf, wilsonInterval } from './chartMath';
import type { ChartDeck } from './ChartDeck';
import { formatPercent } from './runFormat';

interface MatchupMatrixProps {
  decks: ChartDeck[];
  matchups: MatchupRow[];
  players: number;
  onShowGames: (deck: string, vs: string) => void;
}

function Label({ deck }: { deck: ChartDeck }) {
  return (
    <span className="matrix-label">
      <i className="swatch" style={{ background: deck.color }} />
      <span className="matrix-name">{deck.name}</span>
    </span>
  );
}

export function MatchupMatrix({ decks, matchups, players, onShowGames }: MatchupMatrixProps) {
  const pairsNote =
    players > 2
      ? ' With more than 2 seats, every pair of seats in a game counts, and the better placement wins the pair.'
      : '';
  return (
    <div className="matchups">
      <div className="chart-head">
        <h3>Matchups</h3>
      </div>
      <div className="matrix-scroll">
        <table className="matrix" style={{ width: `${(200 + decks.length * 112).toString()}px` }}>
          <thead>
            <tr>
              <td />
              {decks.map((c) => (
                <th key={c.stats.label} scope="col" title={c.name}>
                  <Label deck={c} />
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {decks.map((r) => (
              <tr key={r.stats.label}>
                <th scope="row" title={r.name}>
                  <Label deck={r} />
                </th>
                {decks.map((c) => {
                  const mirror = r.stats.label === c.stats.label;
                  const tile = tileOf(matchups, r.stats.label, c.stats.label);
                  const counted = tile ? tile.wins + tile.losses + tile.ties : 0;
                  if (!tile || counted === 0) {
                    return (
                      <td key={c.stats.label} className="matrix-cell">
                        <div className="matrix-tile muted">-</div>
                      </td>
                    );
                  }
                  const rate = tile.wins / counted;
                  const interval = wilsonInterval(tile.wins, counted);
                  const record = `${tile.wins.toString()} wins, ${tile.losses.toString()} losses, ${tile.ties.toString()} ties in ${tile.games.toString()} games. ${intervalText(interval)}.`;
                  const title = mirror
                    ? `${r.name} against its own copy: the wins are those of the copy that plays first. ${record}`
                    : `${r.name} against ${c.name}: ${record}${pairsNote}`;
                  return (
                    <td key={c.stats.label} className="matrix-cell">
                      <button
                        type="button"
                        className={mirror ? 'matrix-tile muted' : 'matrix-tile'}
                        style={mirror ? undefined : { background: heatColor(rate) }}
                        title={title}
                        aria-label={`${r.name} against ${c.name}: ${formatPercent(rate)}, ${plusMinus(rate, interval)}`}
                        data-matchup={`${r.stats.label}|${c.stats.label}`}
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

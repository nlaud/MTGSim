import type { CSSProperties } from 'react';
import type { GameFilters } from '../api';
import type { RunReport } from '../generated/RunReport';
import { formatCount, formatPercent, ordinal } from './runFormat';
import './replayBrowser.css';

interface RunStatsProps {
  report: RunReport;
  /** Shows the games of the run with these filters. */
  onShowGames: (filters: Partial<GameFilters>) => void;
}

/**
 * A win rate with its 95% interval on a 0 to 100% track. The band is the interval, the tick is
 * the rate, and the faint line marks 50%. The stylesheet draws all three from the variables.
 */
function RateBar({ rate, low, high }: { rate: number; low: number; high: number }) {
  const pct = (v: number) => `${(Math.min(1, Math.max(0, v)) * 100).toFixed(2)}%`;
  const style = { '--low': pct(low), '--high': pct(high), '--rate': pct(rate) } as CSSProperties;
  return (
    <span
      className="rate-bar"
      style={style}
      title={`${formatPercent(rate)} (95% interval ${formatPercent(low)} - ${formatPercent(high)})`}
      aria-hidden="true"
    />
  );
}

function RateCell({ rate, low, high }: { rate: number; low: number; high: number }) {
  return (
    <td className="rate-cell">
      <span className="rate-value">{formatPercent(rate)}</span>
      <RateBar rate={rate} low={low} high={high} />
    </td>
  );
}

function interval(low: number, high: number): string {
  return `${formatPercent(low)} - ${formatPercent(high)}`;
}

/** One headline number of the run, with its name above and a detail below. */
function Figure({ label, value, detail }: { label: string; value: string; detail?: string }) {
  return (
    <div className="figure">
      <dt>{label}</dt>
      <dd className="figure-value">{value}</dd>
      {detail && <dd className="figure-detail">{detail}</dd>}
    </div>
  );
}

/** The statistics of a finished or stopped run: decks, matchups, turn order and game length. */
export function RunStats({ report, onShowGames }: RunStatsProps) {
  const { run, stats } = report;
  const deckIndex = (slug: string) => run.decks.indexOf(slug);
  const deckOfLabel = new Map(stats.decks.map((d) => [d.label, d.deck]));
  // The statistics name a deck by its slug. The run keeps the name to show, such as the name
  // of a saved deck. A subject label is the slug, with the bot after it when the bots differ.
  const deckName = (slug: string) => run.deck_names[deckIndex(slug)] ?? slug;
  const subjectName = (label: string) => {
    const slug = deckOfLabel.get(label) ?? label;
    return label.startsWith(slug) ? deckName(slug) + label.slice(slug.length) : label;
  };
  // In a game where a deck sits more than once, each pair of seats counts, so the results of a
  // matchup can be more than its games.
  const pairsPassGames = stats.matchups.some((m) => m.a_wins + m.b_wins + m.ties > m.games);
  const places = Math.max(stats.players, ...stats.decks.map((d) => d.placement_counts.length));
  const showBot = new Set(stats.decks.map((d) => d.bot)).size > 1;
  const showGames = (deck: string, vs?: string) => {
    const index = deckIndex(deck);
    const against = vs === undefined ? -1 : deckIndex(vs);
    onShowGames({
      deck: index < 0 ? '' : index.toString(),
      vs: against < 0 ? '' : against.toString(),
    });
  };

  return (
    <div className="run-stats">
      {run.stopped && (
        <div className="replay-notice" role="status">
          This run was stopped after {formatCount(stats.games)} of {formatCount(run.games)} games.
          The statistics count the games played.
        </div>
      )}

      <dl className="figures">
        <Figure
          label="Games"
          value={formatCount(stats.games)}
          detail={`${run.players.toString()} seats`}
        />
        <Figure
          label="Turns"
          value={stats.length.turns.mean.toFixed(1)}
          detail={`median ${stats.length.turns.median.toFixed(0)}, p90 ${stats.length.turns.p90.toFixed(0)}`}
        />
        <Figure
          label="Decisions"
          value={formatCount(Math.round(stats.length.decisions.mean))}
          detail={`median ${formatCount(Math.round(stats.length.decisions.median))}`}
        />
        <Figure
          label="Mulligans"
          value={stats.mulligans.mean_per_seat.toFixed(2)}
          detail={`per seat, ${formatPercent(stats.mulligans.keep_rate_on_7)} keep 7`}
        />
        <Figure
          label="Capped"
          value={formatCount(stats.capped.count)}
          detail={
            stats.games > 0 ? `${formatPercent(stats.capped.count / stats.games)} of games` : ''
          }
        />
        <Figure
          label="Engine errors"
          value={formatCount(stats.errors.count)}
          detail={stats.errors.count > 0 ? 'left out of the statistics' : 'none'}
        />
      </dl>

      <section className="stats-section" aria-label="Decks">
        <h3>Decks</h3>
        <table className="browser-table stats-table">
          <thead>
            <tr>
              <th>Deck</th>
              {showBot && <th>Bot</th>}
              <th className="num">Games</th>
              <th>Win rate</th>
              <th className="num">95% interval</th>
              <th className="num">Avg place</th>
              {Array.from({ length: places }, (_, i) => (
                <th key={i} className="num">
                  {ordinal(i + 1)}
                </th>
              ))}
              <th className="num">Draws</th>
              <th className="num">Mulligans</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {stats.decks.map((d) => (
              <tr key={d.label} data-deck={d.deck}>
                <td className="stats-name">{deckName(d.deck)}</td>
                {showBot && <td className="muted">{d.bot}</td>}
                <td className="num">{formatCount(d.games)}</td>
                <RateCell rate={d.win_rate} low={d.win_ci_low} high={d.win_ci_high} />
                <td className="num muted">{interval(d.win_ci_low, d.win_ci_high)}</td>
                <td className="num">{d.avg_placement.toFixed(2)}</td>
                {Array.from({ length: places }, (_, i) => (
                  <td key={i} className="num">
                    {formatCount(d.placement_counts[i] ?? 0)}
                  </td>
                ))}
                <td className="num">{formatCount(d.draws)}</td>
                <td className="num">{d.mean_mulligans.toFixed(2)}</td>
                <td className="open-cell">
                  <button
                    type="button"
                    className="text-btn"
                    onClick={() => {
                      showGames(d.deck);
                    }}
                    aria-label={`Games of ${subjectName(d.label)}`}
                  >
                    Games
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>

      {stats.matchups.length > 0 && (
        <section className="stats-section" aria-label="Matchups">
          <h3>Matchups</h3>
          <table className="browser-table stats-table">
            <thead>
              <tr>
                <th>Deck</th>
                <th>Against</th>
                <th className="num">Games</th>
                <th className="num">Wins</th>
                <th className="num">Losses</th>
                <th className="num">Ties</th>
                <th>Win rate</th>
                <th className="num">95% interval</th>
                <th className="num" title="Mean turns of the games of the pair">
                  Turns
                </th>
                <th />
              </tr>
            </thead>
            <tbody>
              {stats.matchups.map((m) => {
                // The same deck and bot on both sides: the sides are the copy that plays first
                // of the two and the copy that plays later.
                const self = m.a === m.b;
                return (
                  <tr key={`${m.a}|${m.b}`} data-matchup={`${m.a}|${m.b}`}>
                    <td className="stats-name">
                      {subjectName(m.a)}
                      {self && <span className="side-note">plays first</span>}
                    </td>
                    <td className="stats-name">
                      {subjectName(m.b)}
                      {self && <span className="side-note">plays later</span>}
                      {m.mirror && (
                        <span className="side-note" title="Both sides play this deck.">
                          Mirror
                        </span>
                      )}
                    </td>
                    <td className="num">{formatCount(m.games)}</td>
                    <td className="num">{formatCount(m.a_wins)}</td>
                    <td className="num">{formatCount(m.b_wins)}</td>
                    <td className="num">{formatCount(m.ties)}</td>
                    <RateCell rate={m.a_win_rate} low={m.a_ci_low} high={m.a_ci_high} />
                    <td className="num muted">{interval(m.a_ci_low, m.a_ci_high)}</td>
                    <td
                      className="num"
                      title={
                        m.turns.mean > 0
                          ? `median ${m.turns.median.toFixed(0)}, p90 ${m.turns.p90.toFixed(0)}`
                          : undefined
                      }
                    >
                      {m.turns.mean > 0 ? m.turns.mean.toFixed(1) : '-'}
                    </td>
                    <td className="open-cell">
                      <button
                        type="button"
                        className="text-btn"
                        onClick={() => {
                          showGames(deckOfLabel.get(m.a) ?? m.a, deckOfLabel.get(m.b) ?? m.b);
                        }}
                        aria-label={`Games of ${subjectName(m.a)} against ${subjectName(m.b)}`}
                      >
                        Games
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          {stats.matchups.some((m) => m.a === m.b) && (
            <p className="stats-note">
              A mirror of one deck and bot compares its two copies by turn order: the wins are those
              of the copy that plays first.
            </p>
          )}
          {stats.players > 2 && (
            <p className="stats-note">
              With more than 2 seats, a matchup counts every pair of seats in a game: the better
              placement wins the pair.
              {pairsPassGames &&
                ' A game where a deck sits more than once has more than one pair, so the wins, losses and ties can add up to more than the games.'}
            </p>
          )}
        </section>
      )}

      <section className="stats-section" aria-label="Turn order">
        <h3>Turn order</h3>
        <table className="browser-table stats-table">
          <thead>
            <tr>
              <th>Seat in turn order</th>
              <th className="num">Seats</th>
              <th className="num">Wins</th>
              <th>Win rate</th>
              <th className="num">95% interval</th>
            </tr>
          </thead>
          <tbody>
            {stats.turn_order.map((o) => (
              <tr key={o.position} data-position={o.position}>
                <td className="stats-name">
                  {stats.players === 2
                    ? o.position === 1
                      ? 'On the play'
                      : 'On the draw'
                    : `${ordinal(o.position)} to play`}
                </td>
                <td className="num">{formatCount(o.seats)}</td>
                <td className="num">{formatCount(o.wins)}</td>
                <RateCell rate={o.win_rate} low={o.win_ci_low} high={o.win_ci_high} />
                <td className="num muted">{interval(o.win_ci_low, o.win_ci_high)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>
    </div>
  );
}

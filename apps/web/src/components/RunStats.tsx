import { useMemo } from 'react';
import type { GameFilters } from '../api';
import type { RunReport } from '../generated/RunReport';
import type { ChartDeck } from './ChartDeck';
import { assignDeckColors, NO_COLOR_WEIGHTS } from './deckColors';
import { MatchupMatrix } from './MatchupMatrix';
import { formatCount } from './runFormat';
import { TurnOrderBar } from './TurnOrderBar';
import { WinRatePie } from './WinRatePie';
import './replayBrowser.css';

interface RunStatsProps {
  report: RunReport;
  onShowGames: (filters: Partial<GameFilters>) => void;
}

function Figure({ label, value }: { label: string; value: string }) {
  return (
    <div className="figure">
      <dt>{label}</dt>
      <dd className="figure-value">{value}</dd>
    </div>
  );
}

export function RunStats({ report, onShowGames }: RunStatsProps) {
  const { run, stats } = report;
  const decks = useMemo<ChartDeck[]>(() => {
    const colors = assignDeckColors(
      stats.decks.map((d) => run.deck_colors[run.decks.indexOf(d.deck)] ?? NO_COLOR_WEIGHTS),
    );
    return stats.decks.map((d, i) => ({
      stats: d,
      name: run.deck_names[run.decks.indexOf(d.deck)] ?? d.deck,
      color: colors[i] ?? '',
    }));
  }, [run, stats.decks]);
  const byStrength = useMemo(
    () => [...decks].sort((a, b) => b.stats.win_rate - a.stats.win_rate),
    [decks],
  );
  const places = Math.max(stats.players, ...stats.decks.map((d) => d.placement_counts.length));
  const showBot = new Set(stats.decks.map((d) => d.bot)).size > 1;
  const showGames = (deck: string, vs?: string) => {
    const index = run.decks.indexOf(deck);
    const against = vs === undefined ? -1 : run.decks.indexOf(vs);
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
        <Figure label="Games" value={formatCount(stats.games)} />
        <Figure label="Turns" value={stats.length.turns.mean.toFixed(1)} />
        <Figure label="Decisions" value={formatCount(Math.round(stats.length.decisions.mean))} />
        <Figure label="Mulligans" value={stats.mulligans.mean_per_seat.toFixed(2)} />
        <Figure label="Capped" value={formatCount(stats.capped.count)} />
        <Figure label="Engine errors" value={formatCount(stats.errors.count)} />
      </dl>

      <div className="stats-charts">
        <section aria-label="Win rates">
          <WinRatePie
            decks={decks}
            games={stats.games}
            places={places}
            showBot={showBot}
            onShowGames={showGames}
          />
        </section>
        <section aria-label="Turn order">
          <TurnOrderBar rows={stats.turn_order} players={stats.players} />
        </section>
      </div>

      {stats.matchups.length > 0 && (
        <section aria-label="Matchups">
          <MatchupMatrix
            decks={byStrength}
            matchups={stats.matchups}
            matrix={stats.matrix}
            players={stats.players}
            onShowGames={showGames}
          />
        </section>
      )}
    </div>
  );
}

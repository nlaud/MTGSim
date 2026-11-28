import { useEffect, useMemo, useState } from 'react';
import {
  NO_GAME_FILTERS,
  deleteRun,
  fetchRunStatus,
  stopRun,
  type GameFilters,
  type GameSource,
} from '../api';
import type { RunProgress } from '../generated/RunProgress';
import type { RunReport } from '../generated/RunReport';
import type { RunStatus } from '../generated/RunStatus';
import { DeleteIcon } from './Icons';
import { GameList } from './GameList';
import { TruncatedNotice } from './GameBrowser';
import { packFacts, usePackInfo } from './packInfo';
import { RunStats } from './RunStats';
import { formatCount } from './runFormat';
import './replayBrowser.css';

/** How often the page asks for the progress of a run that plays. */
const POLL_MS = 1000;

export type RunView = 'stats' | 'games';

interface RunPageProps {
  run: string;
  /** The tab from the address, or null for the default: statistics when the run has them. */
  view: RunView | null;
  onViewChange: (view: RunView) => void;
  onClose: () => void;
  onOpen: (game: number) => void;
  onDeleted: () => void;
}

function reportFacts(report: RunReport): string {
  const { run, stats, timing } = report;
  const format = run.format.charAt(0).toUpperCase() + run.format.slice(1);
  return [
    `${formatCount(stats.games)} games`,
    `${run.players.toString()} seats`,
    format,
    `seed ${run.seed.toString()}`,
    `bots ${run.bots.join(', ')}`,
    `${formatCount(run.kept_games)} replays kept`,
    `${timing.seconds.toFixed(1)} s at ${timing.games_per_second.toFixed(1)} games/s`,
  ].join(', ');
}

function minutesLeft(progress: RunProgress): string | null {
  if (progress.gamesPerSecond <= 0 || progress.done === 0) return null;
  const seconds = (progress.total - progress.done) / progress.gamesPerSecond;
  if (seconds < 60) return 'under a minute left';
  const minutes = Math.round(seconds / 60);
  return `about ${minutes.toString()} ${minutes === 1 ? 'minute' : 'minutes'} left`;
}

function ProgressPanel({ run, progress }: { run: string; progress: RunProgress }) {
  const [error, setError] = useState<string | null>(null);
  const fraction = progress.total > 0 ? progress.done / progress.total : 0;
  const left = minutesLeft(progress);
  return (
    <div className="run-progress-panel" role="status" aria-label="Run progress">
      <div className="run-progress-text">
        <strong>
          {progress.stopping ? 'Stopping' : 'Playing'} {formatCount(progress.done)} of{' '}
          {formatCount(progress.total)} games
        </strong>
        <span>
          {progress.stopping
            ? 'The games already started are finishing.'
            : [`${progress.gamesPerSecond.toFixed(1)} games/s`, left].filter(Boolean).join(', ')}
        </span>
      </div>
      <div
        className="track run-progress-track"
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={progress.total}
        aria-valuenow={progress.done}
        aria-label="Games played"
      >
        <i style={{ width: `${(fraction * 100).toFixed(2)}%` }} />
      </div>
      <button
        type="button"
        className="btn2 run-stop-btn"
        disabled={progress.stopping}
        onClick={() => {
          stopRun(run).catch((err: unknown) => {
            setError(err instanceof Error ? err.message : 'Failed to stop the run');
          });
        }}
      >
        Stop
      </button>
      {error && <div className="replay-error">{error}</div>}
    </div>
  );
}

/** One run of the server: its statistics, its games, and its progress while it plays. */
export function RunPage({ run, view, onViewChange, onClose, onOpen, onDeleted }: RunPageProps) {
  const source = useMemo<GameSource>(() => ({ kind: 'run', name: run }), [run]);
  const [status, setStatus] = useState<RunStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [filters, setFilters] = useState<GameFilters>(NO_GAME_FILTERS);
  // Bumped when a run that played has finished: its pack is complete now.
  const [finishedCount, setFinishedCount] = useState(0);
  const playing = status?.progress != null;
  const { info, error: infoError } = usePackInfo(source, finishedCount);

  useEffect(() => {
    let cancelled = false;
    let timer: number | undefined;
    let wasPlaying = false;
    const poll = () => {
      fetchRunStatus(run).then(
        (next) => {
          if (cancelled) return;
          setStatus(next);
          setStatusError(null);
          if (next.progress) {
            wasPlaying = true;
            timer = window.setTimeout(poll, POLL_MS);
          } else if (wasPlaying) {
            wasPlaying = false;
            setFinishedCount((n) => n + 1);
          }
        },
        (err: unknown) => {
          if (!cancelled)
            setStatusError(err instanceof Error ? err.message : 'Failed to read the run');
        },
      );
    };
    poll();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [run]);

  const report = status?.report ?? null;
  const tab: RunView = view ?? (report ? 'stats' : 'games');

  const handleDelete = async () => {
    const kept = info ? ` and its ${formatCount(info.gameCount)} replays` : '';
    if (!window.confirm(`Delete the run "${run}"${kept}? This cannot be undone.`)) return;
    setDeleting(true);
    setActionError(null);
    try {
      await deleteRun(run);
      onDeleted();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Failed to delete the run');
      setDeleting(false);
    }
  };

  return (
    <div className="replay-browser" role="region" aria-label="Games">
      <div className="browser-head">
        <button type="button" className="replay-btn browser-back" onClick={onClose}>
          All runs
        </button>
        <div className="browser-title">
          <h2>{run}</h2>
          {report ? <p>{reportFacts(report)}</p> : info && !playing && <p>{packFacts(info)}</p>}
        </div>
        {(status !== null || statusError !== null) && !playing && (
          <button
            type="button"
            className="icon-btn danger run-delete-btn"
            disabled={deleting}
            aria-label="Delete run"
            title="Delete run"
            onClick={() => {
              void handleDelete();
            }}
          >
            <DeleteIcon />
          </button>
        )}
      </div>

      {actionError && <div className="replay-error">{actionError}</div>}
      {statusError && <div className="replay-error">{statusError}</div>}
      {status?.error && <div className="replay-error">{status.error}</div>}
      {status === null && statusError === null && (
        <div className="replay-loading">Loading the run...</div>
      )}

      {status?.progress ? (
        <ProgressPanel run={run} progress={status.progress} />
      ) : (
        (status !== null || statusError !== null) && (
          <>
            {report && (
              <div className="run-tabs" role="tablist" aria-label="Run views">
                {(['stats', 'games'] as const).map((v) => (
                  <button
                    key={v}
                    type="button"
                    role="tab"
                    aria-selected={tab === v}
                    className={tab === v ? 'run-tab active' : 'run-tab'}
                    onClick={() => {
                      onViewChange(v);
                    }}
                  >
                    {v === 'stats' ? 'Statistics' : 'Games'}
                  </button>
                ))}
              </div>
            )}
            {tab === 'stats' && report ? (
              <div className="run-stats-scroll">
                <RunStats
                  report={report}
                  onShowGames={(next) => {
                    setFilters({ ...NO_GAME_FILTERS, ...next });
                    onViewChange('games');
                  }}
                />
              </div>
            ) : (
              <>
                <TruncatedNotice info={info} />
                {infoError && <div className="replay-error">{infoError}</div>}
                <GameList
                  key={finishedCount}
                  source={source}
                  info={info}
                  filters={filters}
                  onFiltersChange={setFilters}
                  onOpen={onOpen}
                />
              </>
            )}
          </>
        )
      )}
    </div>
  );
}

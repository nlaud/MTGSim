import { useEffect, useMemo, useState } from 'react';
import {
  ApiError,
  NO_GAME_FILTERS,
  deleteRun,
  fetchRunStatus,
  renameRun,
  stopRun,
  type GameFilters,
  type GameSource,
} from '../api';
import type { RunProgress } from '../generated/RunProgress';
import type { RunReport } from '../generated/RunReport';
import type { RunStatus } from '../generated/RunStatus';
import { EditableTitle } from './EditableTitle';
import { BrowserHead, TruncatedNotice } from './GameBrowser';
import { GameList } from './GameList';
import { DeleteIcon } from './Icons';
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
  /** The run now has this name. */
  onRenamed: (name: string) => void;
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
      <strong>
        {progress.stopping ? 'Stopping' : 'Playing'} {formatCount(progress.done)} of{' '}
        {formatCount(progress.total)} games
      </strong>
      <span className="run-progress-rate">
        {progress.stopping
          ? 'The games already started are finishing.'
          : [`${progress.gamesPerSecond.toFixed(1)} games/s`, left].filter(Boolean).join(', ')}
      </span>
      <button
        type="button"
        className="text-btn"
        disabled={progress.stopping}
        onClick={() => {
          stopRun(run).catch((err: unknown) => {
            setError(err instanceof Error ? err.message : 'Failed to stop the run');
          });
        }}
      >
        Stop
      </button>
      <div
        className="track"
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={progress.total}
        aria-valuenow={progress.done}
        aria-label="Games played"
      >
        <i style={{ width: `${(fraction * 100).toFixed(2)}%` }} />
      </div>
      {error && <div className="replay-error">{error}</div>}
    </div>
  );
}

/** One run of the server: its statistics, its games, and its progress while it plays. */
export function RunPage({
  run,
  view,
  onViewChange,
  onClose,
  onOpen,
  onDeleted,
  onRenamed,
}: RunPageProps) {
  const source = useMemo<GameSource>(() => ({ kind: 'run', name: run }), [run]);
  const [status, setStatus] = useState<RunStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  // The server has no run of this name, for example one that was deleted.
  const [missing, setMissing] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  // The run is being deleted or renamed.
  const [busy, setBusy] = useState(false);
  const [filters, setFilters] = useState<GameFilters>(NO_GAME_FILTERS);
  // Bumped when a run that played has finished: its pack is complete now.
  const [finishedCount, setFinishedCount] = useState(0);
  const playing = status?.progress != null;
  const { info, error: infoError } = usePackInfo(
    source,
    finishedCount,
    status !== null && !playing,
  );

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
          setMissing(false);
          if (next.progress) {
            wasPlaying = true;
            timer = window.setTimeout(poll, POLL_MS);
          } else if (wasPlaying) {
            wasPlaying = false;
            setFinishedCount((n) => n + 1);
          }
        },
        (err: unknown) => {
          if (cancelled) return;
          setMissing(err instanceof ApiError && err.status === 404);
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
    setBusy(true);
    setActionError(null);
    try {
      await deleteRun(run);
      onDeleted();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Failed to delete the run');
      setBusy(false);
    }
  };

  const handleRename = async (name: string) => {
    setBusy(true);
    setActionError(null);
    try {
      await renameRun(run, name);
      onRenamed(name);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Failed to rename the run');
      setBusy(false);
    }
  };

  // The run is known and does not play: it can be renamed and deleted.
  const settled = (status !== null || statusError !== null) && !playing && !missing;

  if (missing) {
    return (
      <div className="replay-browser" role="region" aria-label="Games">
        <BrowserHead
          backLabel="All runs"
          onBack={onClose}
          title={<h2 className="browser-name">{run}</h2>}
          facts={null}
          action={null}
        />
        <p className="runs-empty">
          This server has no run named {run}. It may have been deleted or renamed.
        </p>
      </div>
    );
  }

  return (
    <div className="replay-browser" role="region" aria-label="Games">
      <BrowserHead
        backLabel="All runs"
        onBack={onClose}
        title={
          settled && !busy ? (
            <EditableTitle
              name={run}
              label="Run name"
              hint="Rename run"
              maxLength={200}
              onRename={(name) => {
                void handleRename(name);
              }}
            />
          ) : (
            <h2 className="browser-name">{run}</h2>
          )
        }
        facts={report ? reportFacts(report) : info && !playing ? packFacts(info) : null}
        action={
          settled && (
            <button
              type="button"
              className="icon-btn ghost danger"
              disabled={busy}
              aria-label="Delete run"
              title="Delete run"
              onClick={() => {
                void handleDelete();
              }}
            >
              <DeleteIcon />
            </button>
          )
        }
      />

      {actionError && <div className="replay-error">{actionError}</div>}
      {statusError && <div className="replay-error">{statusError}</div>}
      {status?.error && <div className="replay-error">{status.error}</div>}
      {status === null && statusError === null && (
        <div className="replay-loading">Loading the run...</div>
      )}

      {status?.progress ? (
        <ProgressPanel run={run} progress={status.progress} />
      ) : (
        settled && (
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
              <RunStats
                report={report}
                onShowGames={(next) => {
                  setFilters({ ...NO_GAME_FILTERS, ...next });
                  onViewChange('games');
                }}
              />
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

import { useCallback, useEffect, useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import { deleteRun, fetchRuns, stopRun } from '../api';
import type { RunSummary } from '../generated/RunSummary';
import { DeleteIcon } from './Icons';
import { NewRunForm } from './NewRunForm';
import { formatCount } from './runFormat';
import './replayBrowser.css';

/** How often the list asks for the progress of the runs that play. */
const POLL_MS = 1000;

interface ReplayPickerProps {
  onFile: (file: File) => void;
  onRunStarted: (name: string) => void;
  error: string | null;
  isLoading: boolean;
}

function formatDate(ms: number): string {
  return new Date(ms).toLocaleString('en-US', {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

function RunTag({ run }: { run: RunSummary }) {
  if (run.progress) {
    return <span className="note-badge run-tag playing">Playing</span>;
  }
  if (run.stopped) {
    return (
      <span
        className="note-badge run-tag"
        title="This run was stopped before it played all its games."
      >
        Stopped
      </span>
    );
  }
  if (run.unfinished) {
    return (
      <span
        className="note-badge run-tag"
        title="This run has no summary yet: another program plays it, or it ended early."
      >
        Unfinished
      </span>
    );
  }
  return null;
}

/** The start of the Replays screen: a new run, the runs on the server, and a file to open. */
export function ReplayPicker({ onFile, onRunStarted, error, isLoading }: ReplayPickerProps) {
  const [dragActive, setDragActive] = useState(false);
  const [runs, setRuns] = useState<RunSummary[] | null>(null);
  const [runsError, setRunsError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [busyRun, setBusyRun] = useState<string | null>(null);
  // Bumped to list the runs again after a change.
  const [listCount, setListCount] = useState(0);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    let cancelled = false;
    let timer: number | undefined;
    const poll = () => {
      fetchRuns().then(
        (list) => {
          if (cancelled) return;
          setRuns(list);
          setRunsError(null);
          if (list.some((r) => r.progress)) timer = window.setTimeout(poll, POLL_MS);
        },
        (err: unknown) => {
          if (!cancelled) setRunsError(err instanceof Error ? err.message : 'Failed to list runs');
        },
      );
    };
    poll();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [listCount]);

  const act = useCallback(async (name: string, action: () => Promise<void>) => {
    setBusyRun(name);
    setActionError(null);
    try {
      await action();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'The action failed');
    } finally {
      setBusyRun(null);
      setListCount((n) => n + 1);
    }
  }, []);

  const removeRun = (run: RunSummary) => {
    const kept = run.keptGames > 0 ? ` and its ${formatCount(run.keptGames)} replays` : '';
    if (!window.confirm(`Delete the run "${run.name}"${kept}? This cannot be undone.`)) return;
    void act(run.name, () => deleteRun(run.name));
  };

  return (
    <div className="replay-open-page" role="region" aria-label="Open replay screen">
      <div className="replay-open-inner">
        <NewRunForm onStarted={onRunStarted} />

        <section className="runs-section" aria-label="Runs on this server">
          <h2>Runs on this server</h2>
          {runsError && <div className="replay-error">{runsError}</div>}
          {actionError && <div className="replay-error">{actionError}</div>}
          {runs === null && !runsError && <p className="runs-empty">Looking for runs...</p>}
          {runs?.length === 0 && (
            <p className="runs-empty">
              No runs yet. Start one above, or run the simulator with a run folder in the runs
              folder of the server.
            </p>
          )}
          {runs !== null && runs.length > 0 && (
            <table className="browser-table runs-table" aria-label="Runs">
              <thead>
                <tr>
                  <th>Run</th>
                  <th>Date</th>
                  <th className="num">Games</th>
                  <th className="num">Kept</th>
                  <th className="num">Decks</th>
                  <th className="num">Seats</th>
                  <th>Bots</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {runs.map((run) => (
                  <tr key={run.name} data-run={run.name}>
                    <td>
                      <Link
                        className="run-link"
                        to={`/replays?run=${encodeURIComponent(run.name)}`}
                      >
                        {run.name}
                      </Link>
                      <RunTag run={run} />
                    </td>
                    <td>{formatDate(run.date)}</td>
                    {run.progress ? (
                      <td className="num run-progress-cell" colSpan={2}>
                        <span>
                          {formatCount(run.progress.done)} / {formatCount(run.progress.total)}
                        </span>
                        <span
                          className="track"
                          role="progressbar"
                          aria-label={`Games played in ${run.name}`}
                          aria-valuemin={0}
                          aria-valuemax={run.progress.total}
                          aria-valuenow={run.progress.done}
                        >
                          <i
                            style={{
                              width: `${((run.progress.done / Math.max(1, run.progress.total)) * 100).toFixed(2)}%`,
                            }}
                          />
                        </span>
                      </td>
                    ) : (
                      <>
                        <td className="num">{formatCount(run.games)}</td>
                        <td className="num">{formatCount(run.keptGames)}</td>
                      </>
                    )}
                    <td className="num">{run.decks}</td>
                    <td className="num">{run.playerCount}</td>
                    <td>{run.bots.join(', ')}</td>
                    <td className="open-cell">
                      {run.progress ? (
                        <button
                          type="button"
                          className="btn2"
                          disabled={busyRun === run.name || run.progress.stopping}
                          onClick={() => {
                            void act(run.name, () => stopRun(run.name));
                          }}
                          aria-label={`Stop ${run.name}`}
                        >
                          {run.progress.stopping ? 'Stopping' : 'Stop'}
                        </button>
                      ) : (
                        <button
                          type="button"
                          className="icon-btn danger"
                          disabled={busyRun === run.name}
                          onClick={() => {
                            removeRun(run);
                          }}
                          aria-label={`Delete ${run.name}`}
                          title="Delete run"
                        >
                          <DeleteIcon />
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>

        <div
          className={`replay-drop-zone ${dragActive ? 'drag-active' : ''}`}
          onDragOver={(e) => {
            e.preventDefault();
            setDragActive(true);
          }}
          onDragLeave={() => {
            setDragActive(false);
          }}
          onDrop={(e) => {
            e.preventDefault();
            setDragActive(false);
            const dropped = e.dataTransfer.files[0];
            if (dropped) onFile(dropped);
          }}
          onClick={() => {
            fileInputRef.current?.click();
          }}
          role="button"
          tabIndex={0}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              fileInputRef.current?.click();
            }
          }}
          aria-label="Upload replay file"
        >
          <input
            ref={fileInputRef}
            type="file"
            accept=".json,.mtgr,.mtgpack,application/json"
            style={{ display: 'none' }}
            onChange={(e) => {
              const selected = e.target.files?.[0];
              e.target.value = '';
              if (selected) onFile(selected);
            }}
            aria-label="Replay file input"
          />
          <div className="replay-drop-title">Open a Replay</div>
          <div className="replay-drop-subtitle">
            Drop a .json, .mtgr or .mtgpack file here, or click to choose from your computer
          </div>
          <button
            type="button"
            className="replay-choose-btn"
            onClick={(e) => {
              e.stopPropagation();
              fileInputRef.current?.click();
            }}
          >
            Choose replay file
          </button>
        </div>
        {error && <div className="replay-error">{error}</div>}
        {isLoading && <div className="replay-loading">Loading replay...</div>}
      </div>
    </div>
  );
}

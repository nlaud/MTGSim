import { useCallback, useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { deleteRun, fetchRuns, stopRun } from '../api';
import type { RunSummary } from '../generated/RunSummary';
import { DeleteIcon, PlusIcon } from './Icons';
import { NewRunForm } from './NewRunForm';
import { TableDialog } from './table/TableDialog';
import { formatCount } from './runFormat';
import './replayBrowser.css';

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
    return <span className="run-tag playing">Playing</span>;
  }
  if (run.stopped) {
    return (
      <span className="run-tag" title="This run was stopped before it played all its games.">
        Stopped
      </span>
    );
  }
  if (run.unfinished) {
    return (
      <span
        className="run-tag"
        title="This run has no summary yet: another program plays it, or it ended early."
      >
        Unfinished
      </span>
    );
  }
  return null;
}

export function ReplayPicker({ onFile, onRunStarted, error, isLoading }: ReplayPickerProps) {
  const [dragActive, setDragActive] = useState(false);
  const [runs, setRuns] = useState<RunSummary[] | null>(null);
  const [runsError, setRunsError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [busyRun, setBusyRun] = useState<string | null>(null);
  const [listCount, setListCount] = useState(0);
  const [newRunOpen, setNewRunOpen] = useState(false);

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
    <div
      className={dragActive ? 'replay-page drag-active' : 'replay-page'}
      role="region"
      aria-label="Open replay screen"
      onDragOver={(e) => {
        e.preventDefault();
        setDragActive(true);
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDragActive(false);
      }}
      onDrop={(e) => {
        e.preventDefault();
        setDragActive(false);
        const dropped = e.dataTransfer.files[0];
        if (dropped) onFile(dropped);
      }}
    >
      <section className="runs-section" aria-label="Runs on this server">
        <div className="runs-head">
          <h2>Runs on this server</h2>
          <button
            type="button"
            className="icon-btn"
            aria-label="New run"
            title="New run"
            onClick={() => {
              setNewRunOpen(true);
            }}
          >
            <PlusIcon />
          </button>
        </div>
        {runsError && <div className="replay-error">{runsError}</div>}
        {actionError && <div className="replay-error">{actionError}</div>}
        {runs === null && !runsError && <p className="runs-empty">Looking for runs...</p>}
        {runs?.length === 0 && <p className="runs-empty">No runs yet</p>}
        {runs !== null && runs.length > 0 && (
          <table className="browser-table" aria-label="Runs">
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
                  <td className="run-name-cell">
                    <Link className="run-link" to={`/replays?run=${encodeURIComponent(run.name)}`}>
                      {run.name}
                    </Link>
                    <RunTag run={run} />
                  </td>
                  <td>{formatDate(run.date)}</td>
                  {run.progress ? (
                    <td className="num run-progress-cell" colSpan={2}>
                      {formatCount(run.progress.done)} / {formatCount(run.progress.total)}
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
                        className="text-btn"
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
                        className="icon-btn ghost danger"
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

      {newRunOpen && (
        <TableDialog
          title="New run"
          className="start-dialog"
          onCancel={() => {
            setNewRunOpen(false);
          }}
        >
          <NewRunForm onStarted={onRunStarted} />
        </TableDialog>
      )}

      <section className="open-file" aria-label="Open a replay file">
        <h2>Open a replay file</h2>
        <p>
          Drop a .json, .mtgr or .mtgpack file anywhere on this page, or{' '}
          <label className="text-btn">
            choose one
            <input
              type="file"
              className="sr-only"
              accept=".json,.mtgr,.mtgpack,application/json"
              onChange={(e) => {
                const selected = e.target.files?.[0];
                e.target.value = '';
                if (selected) onFile(selected);
              }}
              aria-label="Choose a replay file"
            />
          </label>
          .
        </p>
      </section>
      {error && <div className="replay-error">{error}</div>}
      {isLoading && <p className="replay-loading">Loading replay...</p>}
    </div>
  );
}

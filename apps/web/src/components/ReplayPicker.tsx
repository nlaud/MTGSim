import { useEffect, useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import { fetchRuns } from '../api';
import type { RunSummary } from '../generated/RunSummary';
import './replayBrowser.css';

interface ReplayPickerProps {
  onFile: (file: File) => void;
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

/** The start of the Replays screen: runs on the server, and a file to open. */
export function ReplayPicker({ onFile, error, isLoading }: ReplayPickerProps) {
  const [dragActive, setDragActive] = useState(false);
  const [runs, setRuns] = useState<RunSummary[] | null>(null);
  const [runsError, setRunsError] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    let cancelled = false;
    fetchRuns().then(
      (list) => {
        if (!cancelled) setRuns(list);
      },
      (err: unknown) => {
        if (!cancelled) setRunsError(err instanceof Error ? err.message : 'Failed to list runs');
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  return (
    <div className="replay-open-page" role="region" aria-label="Open replay screen">
      <div className="replay-open-inner">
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

        <section className="runs-section" aria-label="Runs on this server">
          <h2>Runs on this server</h2>
          {runsError && <div className="replay-error">{runsError}</div>}
          {runs === null && !runsError && <p className="runs-empty">Looking for runs...</p>}
          {runs?.length === 0 && (
            <p className="runs-empty">
              No runs yet. A run of the simulator writes a folder with a replays.mtgpack file into
              the runs folder of the server.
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
                      {run.unfinished && (
                        <span
                          className="note-badge run-unfinished"
                          title="This run has no summary yet: it is still running, or it stopped early."
                        >
                          Unfinished
                        </span>
                      )}
                    </td>
                    <td>{formatDate(run.date)}</td>
                    <td className="num">{run.games.toLocaleString('en-US')}</td>
                    <td className="num">{run.keptGames.toLocaleString('en-US')}</td>
                    <td className="num">{run.decks}</td>
                    <td className="num">{run.playerCount}</td>
                    <td>{run.bots.join(', ')}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
      </div>
    </div>
  );
}

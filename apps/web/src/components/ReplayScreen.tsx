import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import {
  createReplaySession,
  fetchReplayFrame,
  fetchReplayTimeline,
  startReplayGame,
} from '../api';
import type { ReplayFile } from '../generated/ReplayFile';
import type { ReplayFrameResponse } from '../generated/ReplayFrameResponse';
import type { TimelineEntry } from '../generated/TimelineEntry';
import { TableScreen } from './TableScreen';
import { ReplayControlsBar } from './table/ReplayControlsBar';
import {
  findNextPhaseStep,
  findNextTurnStep,
  findPrevPhaseStep,
  findPrevTurnStep,
} from './table/replayHelpers';

export function ReplayScreen() {
  const navigate = useNavigate();

  const [replayFile, setReplayFile] = useState<ReplayFile | null>(null);
  const [replayId, setReplayId] = useState<string | null>(null);
  const [playerCount, setPlayerCount] = useState<number>(2);
  const [totalSteps, setTotalSteps] = useState<number>(0);
  const [timeline, setTimeline] = useState<TimelineEntry[]>([]);
  const [step, setStep] = useState<number>(0);
  const [perspective, setPerspective] = useState<'full' | number>('full');
  const [frame, setFrame] = useState<ReplayFrameResponse | null>(null);
  const [isLoading, setIsLoading] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);
  const [dragActive, setDragActive] = useState<boolean>(false);

  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const playerNames = useMemo(() => {
    return Array.from({ length: playerCount }, (_, i) => `Seat ${(i + 1).toString()}`);
  }, [playerCount]);

  const loadReplayFile = useCallback(async (file: ReplayFile) => {
    setIsLoading(true);
    setError(null);
    try {
      const created = await createReplaySession(file);
      const timelineEntries = await fetchReplayTimeline(created.replayId);
      const initialFrame = await fetchReplayFrame(created.replayId, 0, 'full');

      setReplayFile(file);
      setReplayId(created.replayId);
      setPlayerCount(created.playerCount);
      setTotalSteps(created.totalSteps);
      setTimeline(timelineEntries);
      setStep(0);
      setPerspective('full');
      setFrame(initialFrame);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load replay');
    } finally {
      setIsLoading(false);
    }
  }, []);

  const handleFileChange = useCallback(
    (e: React.ChangeEvent<HTMLInputElement>) => {
      const selected = e.target.files?.[0];
      if (!selected) return;
      const reader = new FileReader();
      reader.onload = () => {
        try {
          const parsed = JSON.parse(reader.result as string) as ReplayFile;
          void loadReplayFile(parsed);
        } catch (err) {
          setError(err instanceof Error ? err.message : 'Invalid JSON file');
        }
      };
      reader.readAsText(selected);
    },
    [loadReplayFile],
  );

  const handleDrop = useCallback(
    (e: React.DragEvent<HTMLDivElement>) => {
      e.preventDefault();
      setDragActive(false);
      const dropped = e.dataTransfer.files[0];
      if (!dropped) return;
      const reader = new FileReader();
      reader.onload = () => {
        try {
          const parsed = JSON.parse(reader.result as string) as ReplayFile;
          void loadReplayFile(parsed);
        } catch (err) {
          setError(err instanceof Error ? err.message : 'Invalid JSON file');
        }
      };
      reader.readAsText(dropped);
    },
    [loadReplayFile],
  );

  const goToStep = useCallback(
    async (targetStep: number) => {
      if (!replayId) return;
      const clamped = Math.max(0, Math.min(totalSteps, targetStep));
      setStep(clamped);
      try {
        const nextFrame = await fetchReplayFrame(replayId, clamped, perspective);
        setFrame(nextFrame);
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Failed to fetch frame');
      }
    },
    [replayId, totalSteps, perspective],
  );

  const changePerspective = useCallback(
    async (newPov: 'full' | number) => {
      if (!replayId) return;
      setPerspective(newPov);
      try {
        const nextFrame = await fetchReplayFrame(replayId, step, newPov);
        setFrame(nextFrame);
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Failed to fetch frame');
      }
    },
    [replayId, step],
  );

  const handleTakeOver = useCallback(async () => {
    if (!replayFile) return;
    setIsLoading(true);
    try {
      const gameId = await startReplayGame({
        replay: replayFile,
        upto: step,
      });
      void navigate(`/?game=${encodeURIComponent(gameId)}`);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to take over replay');
      setIsLoading(false);
    }
  }, [replayFile, step, navigate]);

  // Keyboard navigation
  useEffect(() => {
    if (!replayFile || !replayId) return;

    const handleKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        target?.tagName === 'INPUT' ||
        target?.tagName === 'SELECT' ||
        target?.tagName === 'TEXTAREA'
      ) {
        return;
      }

      if (e.key === 'ArrowLeft') {
        e.preventDefault();
        if (e.shiftKey && (e.ctrlKey || e.metaKey)) {
          void goToStep(findPrevTurnStep(timeline, step));
        } else if (e.shiftKey) {
          void goToStep(findPrevPhaseStep(timeline, step));
        } else {
          void goToStep(step - 1);
        }
      } else if (e.key === 'ArrowRight') {
        e.preventDefault();
        if (e.shiftKey && (e.ctrlKey || e.metaKey)) {
          void goToStep(findNextTurnStep(timeline, step, totalSteps));
        } else if (e.shiftKey) {
          void goToStep(findNextPhaseStep(timeline, step, totalSteps));
        } else {
          void goToStep(step + 1);
        }
      } else if (e.key === 'Home') {
        e.preventDefault();
        void goToStep(0);
      } else if (e.key === 'End') {
        e.preventDefault();
        void goToStep(totalSteps);
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => {
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, [replayFile, replayId, step, totalSteps, timeline, goToStep]);

  if (!replayFile || !frame) {
    return (
      <div className="replay-picker-container" role="region" aria-label="Open replay screen">
        <div
          className={`replay-drop-zone ${dragActive ? 'drag-active' : ''}`}
          onDragOver={(e) => {
            e.preventDefault();
            setDragActive(true);
          }}
          onDragLeave={() => {
            setDragActive(false);
          }}
          onDrop={handleDrop}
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
            accept=".json,application/json"
            style={{ display: 'none' }}
            onChange={handleFileChange}
            aria-label="Replay file input"
          />
          <div className="replay-drop-title">Open a Replay</div>
          <div className="replay-drop-subtitle">
            Drop a .json replay file here, or click to choose from your computer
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
    );
  }

  return (
    <div className="replay-screen" role="region" aria-label="Replay viewer screen">
      <ReplayControlsBar
        totalSteps={totalSteps}
        step={step}
        timeline={timeline}
        playerCount={playerCount}
        playerNames={playerNames}
        perspective={perspective}
        onStepChange={(s) => {
          void goToStep(s);
        }}
        onPerspectiveChange={(pov) => {
          void changePerspective(pov);
        }}
        onTakeOver={() => {
          void handleTakeOver();
        }}
        disabled={isLoading}
      />
      <div className="replay-table-wrap">
        <TableScreen
          readOnly
          frame={frame}
          pov={perspective === 'full' ? 'sandbox' : perspective}
          onPovChange={(newPov) => {
            void changePerspective(newPov === 'sandbox' ? 'full' : newPov);
          }}
        />
      </div>
    </div>
  );
}

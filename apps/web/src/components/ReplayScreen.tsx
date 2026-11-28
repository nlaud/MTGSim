import { useCallback, useEffect, useMemo, useState } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router-dom';
import {
  fetchReplayFile,
  fetchReplayFrame,
  fetchReplayTimeline,
  isPackInfo,
  openGame,
  startReplayGame,
  uploadReplayFile,
  type GameSource,
} from '../api';
import type { CreateReplayResponse } from '../generated/CreateReplayResponse';
import type { ReplayFrameResponse } from '../generated/ReplayFrameResponse';
import type { TimelineEntry } from '../generated/TimelineEntry';
import { GameBrowser } from './GameBrowser';
import { ReplayPicker } from './ReplayPicker';
import { RunPage, type RunView } from './RunPage';
import { TableScreen } from './TableScreen';
import { ReplayControlsBar } from './table/ReplayControlsBar';
import {
  findNextPhaseStep,
  findNextTurnStep,
  findPrevPhaseStep,
  findPrevTurnStep,
} from './table/replayHelpers';

/** The viewer key of a replay that is not behind the address of the page. */
const LOCAL_KEY = 'local';

function gameKey(run: string, game: string): string {
  return `run:${run}:${game}`;
}

export function ReplayScreen() {
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const runParam = params.get('run');
  const gameParam = params.get('game');
  const viewParam = params.get('view');
  const runView: RunView | null = viewParam === 'stats' || viewParam === 'games' ? viewParam : null;

  // Which replay the page shows: the address for a game of a run, else the opened file.
  const urlKey = runParam ? (gameParam ? gameKey(runParam, gameParam) : null) : LOCAL_KEY;

  const [viewerKey, setViewerKey] = useState<string | null>(null);
  const [replayId, setReplayId] = useState<string | null>(null);
  const [playerCount, setPlayerCount] = useState<number>(2);
  const [totalSteps, setTotalSteps] = useState<number>(0);
  const [timeline, setTimeline] = useState<TimelineEntry[]>([]);
  const [step, setStep] = useState<number>(0);
  const [perspective, setPerspective] = useState<'full' | number>('full');
  const [frame, setFrame] = useState<ReplayFrameResponse | null>(null);
  const [isLoading, setIsLoading] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);
  const [linkError, setLinkError] = useState<{ key: string; message: string } | null>(null);
  const [uploadedPack, setUploadedPack] = useState<string | null>(null);

  // One object per pack, so the game list does not load again on every render.
  const packSource = useMemo<GameSource | null>(
    () => (uploadedPack ? { kind: 'pack', id: uploadedPack } : null),
    [uploadedPack],
  );

  const playerNames = useMemo(() => {
    return Array.from({ length: playerCount }, (_, i) => `Seat ${(i + 1).toString()}`);
  }, [playerCount]);

  const showViewer = viewerKey !== null && viewerKey === urlKey && frame !== null && replayId;

  /** Loads the timeline and the first frame of a new session, and shows it under `key`. */
  const showSession = useCallback(async (created: CreateReplayResponse, key: string) => {
    const timelineEntries = await fetchReplayTimeline(created.replayId);
    const initialFrame = await fetchReplayFrame(created.replayId, 0, 'full');
    setReplayId(created.replayId);
    setPlayerCount(created.playerCount);
    setTotalSteps(created.totalSteps);
    setTimeline(timelineEntries);
    setStep(0);
    setPerspective('full');
    setFrame(initialFrame);
    setViewerKey(key);
  }, []);

  // A game of a run opened by its address: from the list, a link or a typed address.
  useEffect(() => {
    if (!runParam || !gameParam) return;
    const key = gameKey(runParam, gameParam);
    let cancelled = false;
    const source: GameSource = { kind: 'run', name: runParam };
    const game = Number(gameParam);
    const opened =
      Number.isInteger(game) && game >= 0
        ? openGame(source, game)
        : Promise.reject(new Error(`Invalid game number "${gameParam}"`));
    opened
      .then((created) => showSession(created, key))
      .catch((err: unknown) => {
        if (cancelled) return;
        setLinkError({
          key,
          message: err instanceof Error ? err.message : 'Failed to open the game',
        });
      });
    return () => {
      cancelled = true;
    };
  }, [runParam, gameParam, showSession]);

  const openFile = useCallback(
    async (file: File) => {
      setIsLoading(true);
      setError(null);
      try {
        const result = await uploadReplayFile(file);
        if (isPackInfo(result)) {
          setUploadedPack(result.packId);
        } else {
          await showSession(result, LOCAL_KEY);
        }
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Failed to load replay');
      } finally {
        setIsLoading(false);
      }
    },
    [showSession],
  );

  const openPackGame = useCallback(
    async (game: number) => {
      if (!uploadedPack) return;
      setIsLoading(true);
      setError(null);
      try {
        const created = await openGame({ kind: 'pack', id: uploadedPack }, game);
        await showSession(created, LOCAL_KEY);
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Failed to open the game');
      } finally {
        setIsLoading(false);
      }
    },
    [uploadedPack, showSession],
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
    if (!replayId) return;
    setIsLoading(true);
    try {
      const replay = await fetchReplayFile(replayId);
      const gameId = await startReplayGame({ replay, upto: step });
      void navigate(`/?game=${encodeURIComponent(gameId)}`);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to take over replay');
      setIsLoading(false);
    }
  }, [replayId, step, navigate]);

  // Leaves the viewer: back to the games of the run or of the uploaded pack, or to the picker.
  const handleBack = useCallback(() => {
    if (runParam) {
      setParams({ run: runParam, view: 'games' });
    } else {
      setViewerKey(null);
      setFrame(null);
    }
  }, [runParam, setParams]);

  // Keyboard navigation
  useEffect(() => {
    if (!showViewer) return;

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
  }, [showViewer, step, totalSteps, timeline, goToStep]);

  if (showViewer) {
    const fromPack = runParam !== null || uploadedPack !== null;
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
          onBack={handleBack}
          backLabel={fromPack ? 'the games' : 'the file picker'}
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

  if (runParam && gameParam) {
    return (
      <div className="replay-page" role="region" aria-label="Opening game">
        {linkError?.key === urlKey ? (
          <>
            <div className="replay-error">{linkError.message}</div>
            <Link className="run-link" to={`/replays?run=${encodeURIComponent(runParam)}`}>
              Back to the games of {runParam}
            </Link>
          </>
        ) : (
          <p className="replay-loading">Opening game {gameParam}...</p>
        )}
      </div>
    );
  }

  if (runParam) {
    return (
      <RunPage
        key={runParam}
        run={runParam}
        view={runView}
        onViewChange={(view) => {
          setParams({ run: runParam, view });
        }}
        onClose={() => {
          setParams({});
        }}
        onOpen={(game) => {
          setParams({ run: runParam, game: game.toString() });
        }}
        onDeleted={() => {
          setParams({});
        }}
        onRenamed={(name) => {
          setParams(runView ? { run: name, view: runView } : { run: name }, { replace: true });
        }}
      />
    );
  }

  if (packSource) {
    return (
      <GameBrowser
        source={packSource}
        closeLabel="Open another"
        onClose={() => {
          setUploadedPack(null);
        }}
        onOpen={(game) => {
          void openPackGame(game);
        }}
        busy={isLoading}
      />
    );
  }

  return (
    <ReplayPicker
      onFile={(file) => {
        void openFile(file);
      }}
      onRunStarted={(name) => {
        setParams({ run: name });
      }}
      error={error}
      isLoading={isLoading}
    />
  );
}

import { useMemo, useState, type CSSProperties } from 'react';
import type { TimelineEntry } from '../../generated/TimelineEntry';
import {
  canStep,
  findTurnStartStep,
  getTurnMarks,
  stepUnit,
  thumbPosition,
  type StepDirection,
  type StepUnit,
} from './replayHelpers';

const THUMB_WIDTH = '14px';

interface ReplayControlsBarProps {
  totalSteps: number;
  step: number;
  timeline: TimelineEntry[];
  playerCount: number;
  playerNames?: string[];
  perspective: 'full' | number;
  onStepChange: (newStep: number) => void;
  onStep: (direction: StepDirection, unit: StepUnit) => void;
  onPerspectiveChange: (newPov: 'full' | number) => void;
  onTakeOver: () => void;
  disabled?: boolean;
}

export function ReplayControlsBar({
  totalSteps,
  step,
  timeline,
  playerCount,
  playerNames = [],
  perspective,
  onStepChange,
  onStep,
  onPerspectiveChange,
  onTakeOver,
  disabled = false,
}: ReplayControlsBarProps) {
  const turnMarks = useMemo(() => getTurnMarks(timeline), [timeline]);
  const maxTurn = useMemo(() => {
    if (timeline.length === 0) return 1;
    const last = timeline[timeline.length - 1];
    return last ? Math.max(1, last.turn) : 1;
  }, [timeline]);

  const currentTurn = useMemo(() => {
    if (timeline.length === 0) return 1;
    const idx = Math.min(step, timeline.length - 1);
    const entry = timeline[idx];
    return entry ? Math.max(1, entry.turn) : 1;
  }, [timeline, step]);

  const [prevCurrentTurn, setPrevCurrentTurn] = useState<number>(currentTurn);
  const [turnInputVal, setTurnInputVal] = useState<string>(currentTurn.toString());

  if (prevCurrentTurn !== currentTurn) {
    setPrevCurrentTurn(currentTurn);
    setTurnInputVal(currentTurn.toString());
  }

  const handleTurnSubmit = () => {
    const parsed = parseInt(turnInputVal, 10);
    if (!isNaN(parsed) && parsed >= 1) {
      const targetStep = findTurnStartStep(timeline, parsed);
      onStepChange(targetStep);
    } else {
      setTurnInputVal(currentTurn.toString());
    }
  };

  const currentLabel = useMemo(() => {
    if (step >= totalSteps) {
      return 'End of replay';
    }
    const entry = timeline[step];
    if (!entry) return '';
    const deciderName =
      playerNames[entry.decidingSeat] ?? `Seat ${(entry.decidingSeat + 1).toString()}`;
    return `${deciderName}: ${entry.label}`;
  }, [step, totalSteps, timeline, playerNames]);

  return (
    <div className="replay-controls-bar" role="toolbar" aria-label="Replay controls">
      <div className="replay-step-buttons">
        <button
          type="button"
          className="replay-btn"
          onClick={(e) => {
            onStep(-1, stepUnit(e));
          }}
          disabled={disabled || !canStep(-1, step, totalSteps)}
          aria-label="Previous decision"
          title="Previous decision. Left arrow. Shift for a phase, Ctrl+Shift for a turn."
        >
          ◀
        </button>
        <button
          type="button"
          className="replay-btn"
          onClick={(e) => {
            onStep(1, stepUnit(e));
          }}
          disabled={disabled || !canStep(1, step, totalSteps)}
          aria-label="Next decision"
          title="Next decision. Right arrow. Shift for a phase, Ctrl+Shift for a turn."
        >
          ▶
        </button>
      </div>

      <div
        className="replay-step-info"
        title="Decisions shown so far, of all decisions in the game"
      >
        <span>
          Step <strong>{step}</strong> / {totalSteps}
        </span>
      </div>

      <span
        className="replay-decision-pill"
        title={step >= totalSteps ? 'No decisions left' : `Decision at this step: ${currentLabel}`}
      >
        {currentLabel || '\u00A0'}
      </span>

      <div className="replay-scrubber-wrap" style={{ '--thumb': THUMB_WIDTH } as CSSProperties}>
        <input
          type="range"
          className="replay-scrubber"
          min={0}
          max={totalSteps}
          value={step}
          style={{ '--fill': thumbPosition(step, totalSteps, THUMB_WIDTH) } as CSSProperties}
          disabled={disabled || totalSteps === 0}
          onChange={(e) => {
            onStepChange(parseInt(e.target.value, 10));
          }}
          aria-label="Replay timeline scrubber"
          title="Game progress. Click or drag to jump. Lines mark turns."
        />
        {totalSteps > 0 && (
          <div className="replay-turn-marks">
            {turnMarks.map((m) => {
              const stepEntry = timeline[Math.min(step, timeline.length - 1)];
              const isActive = stepEntry ? m.turn === stepEntry.turn : m.turn === 1;
              return (
                <span
                  key={m.turn}
                  className={isActive ? 'replay-turn-mark active' : 'replay-turn-mark'}
                  style={{ left: thumbPosition(m.step, totalSteps, THUMB_WIDTH) }}
                />
              );
            })}
          </div>
        )}
      </div>

      <label
        className="replay-turn-control"
        title="Jump to the start of a turn. Type a number and press Enter."
      >
        <span>Turn:</span>
        <input
          type="number"
          className="replay-turn-input"
          min={1}
          max={maxTurn}
          value={turnInputVal}
          disabled={disabled}
          onChange={(e) => {
            setTurnInputVal(e.target.value);
          }}
          onBlur={handleTurnSubmit}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              handleTurnSubmit();
            }
          }}
          aria-label="Jump to turn"
        />
      </label>

      <label className="replay-perspective-control">
        <select
          className="replay-perspective-select"
          title="Whose view of the game to show"

          aria-label="Perspective"
          value={perspective === 'full' ? 'full' : perspective.toString()}
          onChange={(e) => {
            const val = e.target.value;
            if (val === 'full') {
              onPerspectiveChange('full');
            } else {
              onPerspectiveChange(parseInt(val, 10));
            }
          }}
          disabled={disabled}
        >
          <option value="full">Full information</option>
          {Array.from({ length: playerCount }, (_, i) => {
            const name = playerNames[i] ?? `Seat ${(i + 1).toString()}`;
            return (
              <option key={i} value={i.toString()}>
                {name}
              </option>
            );
          })}
        </select>
      </label>

      <button
        type="button"
        className="replay-takeover-btn"
        onClick={onTakeOver}
        disabled={disabled}
        aria-label="Take over here"
        title="Play on from this point, as a new game"
      >
        Take over here
      </button>
    </div>
  );
}

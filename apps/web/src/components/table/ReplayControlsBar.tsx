import { useMemo, useState } from 'react';
import type { TimelineEntry } from '../../generated/TimelineEntry';
import { findTurnStartStep, getTurnMarks } from './replayHelpers';

interface ReplayControlsBarProps {
  totalSteps: number;
  step: number;
  timeline: TimelineEntry[];
  playerCount: number;
  playerNames?: string[];
  perspective: 'full' | number;
  onStepChange: (newStep: number) => void;
  onPerspectiveChange: (newPov: 'full' | number) => void;
  onTakeOver: () => void;
  /** Leaves the viewer for the list of games or files it came from. */
  onBack?: (() => void) | undefined;
  backLabel?: string;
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
  onPerspectiveChange,
  onTakeOver,
  onBack,
  backLabel = 'the list',
  disabled = false,
}: ReplayControlsBarProps) {
  const turnMarks = useMemo(() => getTurnMarks(timeline), [timeline]);
  const maxTurn = useMemo(() => {
    if (timeline.length === 0) return 1;
    const last = timeline[timeline.length - 1];
    return last ? Math.max(1, last.turn) : 1;
  }, [timeline]);

  // Current turn of the step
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
      {onBack && (
        <button
          type="button"
          className="replay-btn"
          onClick={onBack}
          aria-label={`Back to ${backLabel}`}
          title={`Back to ${backLabel}`}
        >
          ←
        </button>
      )}
      <div className="replay-step-buttons">
        <button
          type="button"
          className="replay-btn"
          onClick={() => {
            onStepChange(0);
          }}
          disabled={disabled || step <= 0}
          aria-label="First decision"
          title="First decision (Home)"
        >
          ⏮
        </button>
        <button
          type="button"
          className="replay-btn"
          onClick={() => {
            onStepChange(step - 1);
          }}
          disabled={disabled || step <= 0}
          aria-label="Previous decision"
          title="Previous decision (Left)"
        >
          ◀
        </button>
        <button
          type="button"
          className="replay-btn"
          onClick={() => {
            onStepChange(step + 1);
          }}
          disabled={disabled || step >= totalSteps}
          aria-label="Next decision"
          title="Next decision (Right)"
        >
          ▶
        </button>
        <button
          type="button"
          className="replay-btn"
          onClick={() => {
            onStepChange(totalSteps);
          }}
          disabled={disabled || step >= totalSteps}
          aria-label="Last decision"
          title="Last decision (End)"
        >
          ⏭
        </button>
      </div>

      <div className="replay-step-info">
        <span>
          Step <strong>{step}</strong> / {totalSteps}
        </span>
      </div>

      <span className="replay-decision-pill" title={currentLabel}>
        {currentLabel || '\u00A0'}
      </span>

      <div className="replay-scrubber-wrap">
        <input
          type="range"
          className="replay-scrubber"
          min={0}
          max={totalSteps}
          value={step}
          disabled={disabled || totalSteps === 0}
          onChange={(e) => {
            onStepChange(parseInt(e.target.value, 10));
          }}
          aria-label="Replay timeline scrubber"
        />
        {totalSteps > 0 && (
          <div className="replay-turn-marks">
            {turnMarks.map((m) => {
              const pct = (m.step / totalSteps) * 100;
              const stepEntry = timeline[Math.min(step, timeline.length - 1)];
              const isActive = stepEntry ? m.turn === stepEntry.turn : m.turn === 1;
              const markTitle = m.turn === 0 ? 'Mulligans' : `Turn ${m.turn.toString()}`;
              return (
                <span
                  key={m.turn}
                  className={`replay-turn-mark ${isActive ? 'active' : ''}`}
                  style={{ left: `${pct.toString()}%` }}
                  title={markTitle}
                  onClick={(e) => {
                    e.stopPropagation();
                    onStepChange(m.step);
                  }}
                />
              );
            })}
          </div>
        )}
      </div>

      <label className="replay-turn-control">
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
      >
        Take over here
      </button>
    </div>
  );
}

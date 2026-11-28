import { useState } from 'react';
import type { ChangeEvent, SyntheticEvent } from 'react';
import { RepeatIcon } from '../Icons';
import { formatRepeatCount } from './loopUtils';

export interface LoopControlsProps {
  isRecording?: boolean;
  onStartRecording?: (() => void) | undefined;
  onStopRecording?: (() => void) | undefined;
  onRepeatRecorded?: ((times: string) => void) | undefined;
  errorMessage?: string | null | undefined;
  onClearError?: (() => void) | undefined;
  disabled?: boolean | undefined;
}

/**
 * Loop recording and repetition controls for shortcut execution (rule 733).
 * Floats in the bottom right corner of the battlefield as a collapsed round icon,
 * expanding on hover or focus into a compact control panel.
 */
export function LoopControls({
  isRecording = false,
  onStartRecording,
  onStopRecording,
  onRepeatRecorded,
  errorMessage = null,
  onClearError,
  disabled = false,
}: LoopControlsProps) {
  const [times, setTimes] = useState('1000000');
  const [isOpen, setIsOpen] = useState(false);

  const formatted = formatRepeatCount(times);
  const isValid = Boolean(formatted);
  const buttonLabel = formatted ? `Repeat ${formatted} times` : 'Repeat N times';
  const canRepeat = !isRecording && isValid && !disabled;

  const handleInputChange = (e: ChangeEvent<HTMLInputElement>) => {
    const raw = e.target.value.replace(/[^0-9]/g, '');
    setTimes(raw);
    onClearError?.();
  };

  const handleRepeatSubmit = (e?: SyntheticEvent) => {
    e?.preventDefault();
    if (canRepeat && onRepeatRecorded) {
      onClearError?.();
      onRepeatRecorded(times.trim().replace(/^0+/, ''));
    }
  };

  return (
    <div
      className={`loop-controls${isOpen ? ' is-open' : ''}`}
      aria-label="Loop shortcuts"
      onMouseEnter={() => {
        setIsOpen(true);
      }}
      onMouseLeave={() => {
        setIsOpen(false);
      }}
      onFocus={() => {
        setIsOpen(true);
      }}
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget)) {
          setIsOpen(false);
        }
      }}
    >
      <button
        type="button"
        className="loop-trigger-btn"
        aria-label="Loop shortcuts"
        aria-expanded={isOpen}
        onMouseEnter={() => {
          setIsOpen(true);
        }}
        onFocus={() => {
          setIsOpen(true);
        }}
      >
        <RepeatIcon />
        {isRecording && (
          <span
            className="loop-trigger-rec-dot"
            role="status"
            aria-label="Recording loop shortcut"
          />
        )}
      </button>

      <div className="loop-panel" role="region" aria-label="Loop shortcuts panel">
        <div className="loop-record-row">
          <button
            type="button"
            className="btn2 loop-record-btn"
            disabled={isRecording || disabled}
            onClick={() => {
              onClearError?.();
              onStartRecording?.();
            }}
            aria-label="Record"
          >
            Record
          </button>
          <button
            type="button"
            className="btn2 loop-stop-btn"
            disabled={!isRecording || disabled}
            onClick={() => {
              onClearError?.();
              onStopRecording?.();
            }}
            aria-label="Stop"
          >
            Stop
          </button>
        </div>

        {isRecording && (
          <div className="loop-recording-indicator" role="status" aria-live="polite">
            <span className="rec-dot" aria-hidden="true" />
            <span>Recording loop shortcut...</span>
          </div>
        )}

        <form
          className="loop-repeat-form"
          onSubmit={(e) => {
            e.preventDefault();
            handleRepeatSubmit();
          }}
        >
          <div className="loop-times-row">
            <input
              type="text"
              inputMode="numeric"
              className="loop-times-input"
              value={times}
              onChange={handleInputChange}
              placeholder="Times"
              aria-label="Number of times to repeat"
              disabled={isRecording || disabled}
            />
          </div>
          <button
            type="button"
            className="btn2 loop-repeat-btn"
            disabled={!canRepeat}
            onClick={handleRepeatSubmit}
            data-sound="confirm"
            aria-label={buttonLabel}
            title={buttonLabel}
          >
            {/* The count is in the field above, so the narrow panel shows a short label. */}
            Repeat
          </button>
        </form>

        {errorMessage && (
          <div className="loop-error" role="alert" aria-live="assertive">
            {errorMessage}
          </div>
        )}
      </div>
    </div>
  );
}

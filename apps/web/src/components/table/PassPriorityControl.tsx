interface PassPriorityControlProps {
  priorityPlayerName: string | null;
  canPass: boolean;
  onPass: () => void;
  /** True once the game has ended. */
  gameOver?: boolean;
  /** What the table waits for when nobody holds priority, such as a discard. */
  choiceText?: string | null;
  /** The name of another seat that must decide before play goes on. */
  waitingFor?: string | null;
  /** Switches the point of view to the seat in `waitingFor`. */
  onViewWaitingSeat?: (() => void) | undefined;
  /** True when auto pass is off, so every priority stops for the player. */
  fullControl?: boolean;
  /** The player the full control toggle belongs to. */
  controlSeatName?: string | null;
  /** Turns full control on or off. Control+Shift does the same. */
  onToggleFullControl?: (() => void) | undefined;
}

export function PassPriorityControl({
  priorityPlayerName,
  canPass,
  onPass,
  gameOver = false,
  choiceText = null,
  waitingFor = null,
  onViewWaitingSeat,
  fullControl = false,
  controlSeatName = null,
  onToggleFullControl,
}: PassPriorityControlProps) {
  let status: string;
  if (gameOver) {
    status = 'Game over';
  } else if (waitingFor) {
    status = `Waiting for ${waitingFor}`;
  } else if (priorityPlayerName) {
    status = `${priorityPlayerName} has priority`;
  } else {
    status = choiceText ?? '';
  }

  return (
    <div className="pass">
      {onToggleFullControl && (
        <button
          type="button"
          className={fullControl ? 'pass-mode on' : 'pass-mode'}
          aria-pressed={fullControl}
          title={`Full control gives ${controlSeatName ?? 'this player'} every priority, even with nothing to do. Each player has their own. Toggle it with Control+Shift.`}
          onClick={onToggleFullControl}
        >
          <span className="pass-mode-dot" aria-hidden="true" />
          {controlSeatName ? `${controlSeatName}: ` : ''}
          {fullControl ? 'Full control' : 'Auto pass'}
          <kbd>Ctrl+Shift</kbd>
        </button>
      )}
      <span className="pass-status">
        {status}
        {waitingFor && onViewWaitingSeat && (
          <button type="button" className="pass-switch" onClick={onViewWaitingSeat}>
            View as {waitingFor}
          </button>
        )}
      </span>
      <button
        type="button"
        className="pass-btn"
        disabled={!canPass}
        onClick={onPass}
        aria-label="Pass priority"
      >
        Pass priority
      </button>
    </div>
  );
}

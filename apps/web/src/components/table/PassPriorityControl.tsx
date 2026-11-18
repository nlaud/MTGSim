interface PassPriorityControlProps {
  priorityPlayerName: string | null;
  canPass: boolean;
  onPass: () => void;
  /** True once the game has ended. */
  gameOver?: boolean;
  /** The name of another seat that must decide before play goes on. */
  waitingFor?: string | null;
  /** Switches the point of view to the seat in `waitingFor`. */
  onViewWaitingSeat?: (() => void) | undefined;
  /** True when auto pass is off, so every priority stops for the player. */
  fullControl?: boolean;
  /** Turns full control on or off. Control+Shift does the same. */
  onToggleFullControl?: (() => void) | undefined;
}

export function PassPriorityControl({
  priorityPlayerName,
  canPass,
  onPass,
  gameOver = false,
  waitingFor = null,
  onViewWaitingSeat,
  fullControl = false,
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
    status = 'Choosing opening hands';
  }

  return (
    <div className="pass">
      {onToggleFullControl && (
        <button
          type="button"
          className={fullControl ? 'pass-mode on' : 'pass-mode'}
          aria-pressed={fullControl}
          title="Full control gives you every priority, even with nothing to do. Toggle it with Control+Shift."
          onClick={onToggleFullControl}
        >
          <span className="pass-mode-dot" aria-hidden="true" />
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

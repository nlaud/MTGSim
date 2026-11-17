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
}

export function PassPriorityControl({
  priorityPlayerName,
  canPass,
  onPass,
  gameOver = false,
  waitingFor = null,
  onViewWaitingSeat,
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
      <span className="pass-status">
        {status}
        {waitingFor && onViewWaitingSeat && (
          <button type="button" className="pass-switch" onClick={onViewWaitingSeat}>
            View as {waitingFor}
          </button>
        )}
      </span>
      <button type="button" disabled={!canPass} onClick={onPass} aria-label="Pass priority">
        Pass priority
      </button>
    </div>
  );
}

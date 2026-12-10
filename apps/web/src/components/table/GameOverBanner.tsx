import { useEffect } from 'react';

export interface GameOverBannerProps {
  /** The winner's name, or null for a draw. */
  winnerName: string | null;
  /** Primary reason the game ended (e.g. rule 104.4b mandatory loop). */
  reason?: string | null | undefined;
  /** Why the game ended, such as the log lines that say who lost. */
  details: string[];
  /** Leaves the finished game for the new game screen. A replay has none. */
  onNewGame?: (() => void) | undefined;
  /** Hides the banner, so a replay can show its final board. Escape hides it too. */
  onClose?: (() => void) | undefined;
}

/** Says who won over the middle of the table. The board stays visible to look at. */
export function GameOverBanner({
  winnerName,
  reason,
  details,
  onNewGame,
  onClose,
}: GameOverBannerProps) {
  useEffect(() => {
    if (!onClose) return undefined;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented) return;
      e.preventDefault();
      onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
    };
  }, [onClose]);

  const isLoopDraw =
    winnerName === null &&
    (Boolean(
      reason && (reason.includes('104.4b') || reason.toLowerCase().includes('mandatory loop')),
    ) ||
      details.some((d) => d.includes('104.4b') || d.toLowerCase().includes('mandatory loop')));

  return (
    <div className="game-over-banner" role="status">
      <div className="game-over-card">
        <span className="lab">Game over</span>
        <strong className="game-over-title">
          {winnerName ? `${winnerName} wins` : 'The game is a draw'}
        </strong>
        {isLoopDraw && (
          <div className="game-over-loop-draw" role="alert">
            Draw by mandatory loop (rule 104.4b)
          </div>
        )}
        {reason && !isLoopDraw && <span className="game-over-reason">{reason}</span>}
        {details
          .filter((line) => line !== reason)
          .map((line) => (
            <span key={line} className="game-over-detail">
              {line}
            </span>
          ))}
        {onNewGame && (
          <button
            type="button"
            className="btn2 pri game-over-new"
            data-space-primary=""
            data-sound="confirm"
            onClick={onNewGame}
          >
            New game
          </button>
        )}
        {onClose && (
          <button type="button" className="btn2 game-over-new" onClick={onClose} aria-label="Close">
            Close
            <kbd>Esc</kbd>
          </button>
        )}
      </div>
    </div>
  );
}

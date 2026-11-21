interface GameOverBannerProps {
  /** The winner's name, or null for a draw. */
  winnerName: string | null;
  /** Why the game ended, such as the log lines that say who lost. */
  details: string[];
  /** Leaves the finished game for the new game screen. */
  onNewGame: () => void;
}

/** Says who won over the middle of the table. The board stays visible to look at. */
export function GameOverBanner({ winnerName, details, onNewGame }: GameOverBannerProps) {
  return (
    <div className="game-over-banner" role="status">
      <div className="game-over-card">
        <span className="lab">Game over</span>
        <strong className="game-over-title">
          {winnerName ? `${winnerName} wins` : 'The game is a draw'}
        </strong>
        {details.map((line) => (
          <span key={line} className="game-over-detail">
            {line}
          </span>
        ))}
        <button
          type="button"
          className="btn2 pri game-over-new"
          data-space-primary=""
          data-sound="confirm"
          onClick={onNewGame}
        >
          New game
        </button>
      </div>
    </div>
  );
}

import { TableDialog } from './TableDialog';

export interface RevealDrawnDialogProps {
  /** The name of the card the player just drew. */
  cardName: string;
  onAnswer: (reveal: boolean) => void;
}

/**
 * Asks whether to reveal the card a player just drew, after they looked at it (rule 121.9).
 * The card stays in the hand; a revealed card shows on the table for every player.
 */
export function RevealDrawnDialog({ cardName, onAnswer }: RevealDrawnDialogProps) {
  return (
    <TableDialog
      title="Reveal the card you drew?"
      subtitle={`You drew ${cardName}. Revealing it shows it to every player.`}
      className="reveal-drawn-dialog"
    >
      <div className="modal-foot">
        <span className="modal-hint" role="status" />
        <span className="table-dialog-buttons">
          <button
            type="button"
            className="btn2"
            data-sound="confirm"
            onClick={() => {
              onAnswer(false);
            }}
          >
            Keep hidden
          </button>
          <button
            type="button"
            className="btn2 pri"
            data-space-primary=""
            data-sound="confirm"
            data-autofocus
            onClick={() => {
              onAnswer(true);
            }}
          >
            Reveal
            <kbd>Space</kbd>
          </button>
        </span>
      </div>
    </TableDialog>
  );
}

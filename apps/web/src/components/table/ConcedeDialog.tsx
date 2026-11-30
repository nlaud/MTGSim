import { TableDialog } from './TableDialog';

interface ConcedeDialogProps {
  seatName: string;
  onConfirm: () => void;
  onCancel: () => void;
}

/** Asks to confirm that a seat gives up the game (rule 104.3a). */
export function ConcedeDialog({ seatName, onConfirm, onCancel }: ConcedeDialogProps) {
  return (
    <TableDialog
      title={`Concede the game as ${seatName}?`}
      subtitle="The seat leaves the game and everything it owns leaves with it. This cannot be undone."
      className="concede-dialog"
      onCancel={onCancel}
    >
      <div className="modal-foot">
        <span className="modal-hint modal-note" role="status">
          {seatName} will lose.
        </span>
        <span className="table-dialog-buttons">
          <button type="button" className="btn2" data-autofocus onClick={onCancel}>
            Cancel
          </button>
          <button
            type="button"
            className="btn2 pri danger-btn"
            data-sound="confirm"
            onClick={onConfirm}
          >
            Concede
          </button>
        </span>
      </div>
    </TableDialog>
  );
}

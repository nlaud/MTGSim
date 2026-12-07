import type { Cost } from '../../generated/Cost';
import { formatCardText, formatCosts } from './abilitySummary';
import { TableDialog } from './TableDialog';

interface ClassLevelDialogProps {
  /** The name of the Class. */
  cardName: string;
  /** The level the Class has now. */
  level: number;
  /** The level it reaches. */
  nextLevel: number;
  /** What reaching the next level costs. */
  costs: Cost[];
  onConfirm: () => void;
  onClose: () => void;
}

/**
 * Shows what a click on a Class permanent does: it goes up one level for the cost of the next
 * level bar (rule 717.2). A Class gains levels one at a time and only as a sorcery.
 */
export function ClassLevelDialog({
  cardName,
  level,
  nextLevel,
  costs,
  onConfirm,
  onClose,
}: ClassLevelDialogProps) {
  const cost = formatCardText(formatCosts(costs), cardName);
  return (
    <TableDialog
      title={`Level up: ${cardName}`}
      subtitle={`Level ${level.toString()} to level ${nextLevel.toString()} for ${cost}.`}
      className="class-level-dialog"
      onCancel={onClose}
    >
      <div className="modal-foot">
        <span className="table-dialog-buttons">
          <button type="button" className="btn2" onClick={onClose}>
            Not now
          </button>
          <button
            type="button"
            className="btn2 pri"
            data-autofocus
            data-space-primary=""
            data-sound="confirm"
            onClick={onConfirm}
          >
            Level up {cost}
          </button>
        </span>
      </div>
    </TableDialog>
  );
}

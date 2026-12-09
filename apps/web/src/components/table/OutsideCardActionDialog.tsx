import { CardActionList } from './CardActionList';
import type { CardAction } from './cardActions';
import { CardFace } from './CardChoice';
import { TableDialog } from './TableDialog';

interface OutsideCardActionDialogProps {
  cardName: string;
  imageUrl?: string | null | undefined;
  actions: readonly CardAction[];
  onChoose: (action: CardAction, timeStamp: number) => void;
  onClose: () => void;
}

/**
 * Asks what to do with a card outside the hand that can do more than one thing, such as a card
 * in the graveyard that can be cast and has an ability to activate there.
 */
export function OutsideCardActionDialog({
  cardName,
  imageUrl,
  actions,
  onChoose,
  onClose,
}: OutsideCardActionDialogProps) {
  return (
    <TableDialog
      title={cardName}
      subtitle="Choose what to do with this card."
      className="hand-card-dialog"
      onCancel={onClose}
    >
      <div className="outside-card-actions">
        <CardFace name={cardName} imageUrl={imageUrl} />
        <CardActionList actions={actions} onChoose={onChoose} />
      </div>
      <div className="modal-foot">
        <span className="table-dialog-buttons">
          <button type="button" className="btn2" onClick={onClose}>
            Cancel
            <kbd>Esc</kbd>
          </button>
        </span>
      </div>
    </TableDialog>
  );
}

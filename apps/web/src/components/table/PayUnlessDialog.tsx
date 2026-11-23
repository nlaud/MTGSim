import type { Cost } from '../../generated/Cost';
import { describeCost } from './describeCost';
import { TableDialog } from './TableDialog';

export interface PayUnlessDialogProps {
  /** What must be paid to stop the effect. */
  cost: Cost[];
  /** The name of the permanent whose ability asks. */
  sourceName?: string | undefined;
  onAnswer: (pay: boolean) => void;
}

/**
 * Asks whether to pay a cost to stop an effect from happening (rule 118.12). The game waits for
 * the answer.
 */
export function PayUnlessDialog({ cost, sourceName, onAnswer }: PayUnlessDialogProps) {
  return (
    <TableDialog
      title={sourceName ?? 'Pay or else'}
      subtitle={`Pay ${describeCost(cost)} or the effect happens.`}
      className="pay-unless-dialog"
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
            Don&apos;t pay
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
            Pay
            <kbd>Space</kbd>
          </button>
        </span>
      </div>
    </TableDialog>
  );
}

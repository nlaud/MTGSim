import type { Cost } from '../../generated/Cost';
import { describeCost } from './describeCost';
import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';

export interface WardPayDialogProps {
  /** The cost of the ward ability. */
  cost: Cost[];
  /** The name of the permanent with ward. */
  sourceName?: string | undefined;
  /** The spell or ability that asks, with its rules text. */
  ability?: AskerText | undefined;
  onAnswer: (pay: boolean) => void;
}

/**
 * Asks whether to pay a ward cost, or have the spell or ability countered (rule 702.21a).
 * The game waits for the answer.
 */
export function WardPayDialog({ cost, sourceName, ability, onAnswer }: WardPayDialogProps) {
  return (
    <TableDialog
      title={sourceName ? `Ward: ${sourceName}` : 'Ward'}
      subtitle={`Pay ${describeCost(cost)} or your spell or ability is countered.`}
      ability={ability}
      className="ward-pay-dialog"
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

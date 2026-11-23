import type { Cost } from '../../generated/Cost';
import { formatManaCost } from './manaCost';
import { TableDialog } from './TableDialog';

export interface WardPayDialogProps {
  /** The cost of the ward ability. */
  cost: Cost[];
  /** The name of the permanent with ward. */
  sourceName?: string | undefined;
  onAnswer: (pay: boolean) => void;
}

function describeCost(cost: Cost[]): string {
  return cost
    .map((c) => {
      if (typeof c === 'object' && 'mana' in c) return formatManaCost(c.mana);
      if (typeof c === 'object' && 'payLife' in c && typeof c.payLife === 'object') {
        return 'Pay life';
      }
      return '';
    })
    .filter((text) => text !== '')
    .join(' ');
}

/**
 * Asks whether to pay a ward cost, or have the spell or ability countered (rule 702.21a).
 * The game waits for the answer.
 */
export function WardPayDialog({ cost, sourceName, onAnswer }: WardPayDialogProps) {
  return (
    <TableDialog
      title={sourceName ? `Ward: ${sourceName}` : 'Ward'}
      subtitle={`Pay ${describeCost(cost)} or your spell or ability is countered.`}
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

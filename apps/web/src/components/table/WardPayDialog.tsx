import type { Cost } from '../../generated/Cost';
import { costAction } from './describeCost';
import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';

export interface WardPayDialogProps {
  cost: Cost[];
  sourceName?: string | undefined;
  ability?: AskerText | undefined;
  onAnswer: (pay: boolean) => void;
}

export function WardPayDialog({ cost, sourceName, ability, onAnswer }: WardPayDialogProps) {
  const action = costAction(cost);
  return (
    <TableDialog
      title={sourceName ? `Ward: ${sourceName}` : 'Ward'}
      subtitle={`${action} or your spell or ability is countered.`}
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
            {action}
            <kbd>Space</kbd>
          </button>
        </span>
      </div>
    </TableDialog>
  );
}

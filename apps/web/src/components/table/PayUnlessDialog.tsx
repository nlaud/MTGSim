import type { Cost } from '../../generated/Cost';
import { costAction } from './describeCost';
import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';

export interface PayUnlessDialogProps {
  cost: Cost[];
  ifPaid: boolean;
  orSacrificeSource: boolean;
  sourceName?: string | undefined;
  ability?: AskerText | undefined;
  onAnswer: (pay: boolean) => void;
}

export function PayUnlessDialog({
  cost,
  ifPaid,
  orSacrificeSource,
  sourceName,
  ability,
  onAnswer,
}: PayUnlessDialogProps) {
  const action = costAction(cost);
  const name = sourceName ?? 'it';
  const question = ifPaid
    ? `${action} for the effect?`
    : orSacrificeSource
      ? `${action}, or ${name} is sacrificed.`
      : `${action} or the effect happens.`;
  return (
    <TableDialog
      title={sourceName ?? 'Pay or else'}
      subtitle={question}
      ability={ability}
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
            {orSacrificeSource ? `Sacrifice ${name}` : "Don't pay"}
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

import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';

interface OptionalAbilityDialogProps {
  /** The name of the card with the "you may" ability. */
  sourceName?: string | undefined;
  /** The spell or ability that asks, with its rules text. */
  ability?: AskerText | undefined;
  /** Says whether to do what the ability offers. */
  onAnswer: (accept: boolean) => void;
}

/** Asks whether to do what a "you may" triggered ability offers (rule 603.5). */
export function OptionalAbilityDialog({
  sourceName,
  ability,
  onAnswer,
}: OptionalAbilityDialogProps) {
  return (
    <TableDialog
      title={sourceName ? `Optional: ${sourceName}` : 'Optional ability'}
      subtitle="You may do this when the ability resolves."
      ability={ability}
      className="optional-ability-dialog"
    >
      <div className="modal-foot">
        <span className="modal-hint modal-note" role="status">
          {sourceName ? `Do what ${sourceName} says?` : 'Do it?'}
        </span>
        <span className="table-dialog-buttons">
          <button
            type="button"
            className="btn2"
            onClick={() => {
              onAnswer(false);
            }}
          >
            No
          </button>
          <button
            type="button"
            className="btn2 pri"
            data-autofocus
            data-space-primary=""
            data-sound="confirm"
            onClick={() => {
              onAnswer(true);
            }}
          >
            Yes
          </button>
        </span>
      </div>
    </TableDialog>
  );
}

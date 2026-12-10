import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';

interface OptionalAbilityDialogProps {
  /** The name of the card with the "you may" ability. */
  sourceName?: string | undefined;
  /** The spell or ability that asks, with its rules text. */
  ability?: AskerText | undefined;
  /** The question is about the step that would begin now, not a resolving ability. */
  skipsStep?: boolean | undefined;
  /** Says whether to do what the ability offers. */
  onAnswer: (accept: boolean) => void;
}

function question(sourceName: string | undefined, skipsStep: boolean): string {
  if (skipsStep) return 'Skip the step?';
  return sourceName ? `Do what ${sourceName} says?` : 'Do it?';
}

/**
 * Asks whether to do what a "you may" ability offers (rule 603.5), or whether to skip a step
 * that a permanent lets its controller skip (rule 614.10b).
 */
export function OptionalAbilityDialog({
  sourceName,
  ability,
  skipsStep = false,
  onAnswer,
}: OptionalAbilityDialogProps) {
  return (
    <TableDialog
      title={sourceName ? `Optional: ${sourceName}` : 'Optional ability'}
      subtitle={
        skipsStep
          ? 'You may skip this step before it begins.'
          : 'You may do this when the ability resolves.'
      }
      ability={ability}
      className="optional-ability-dialog"
    >
      <div className="modal-foot">
        <span className="modal-hint modal-note" role="status">
          {question(sourceName, skipsStep)}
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

import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';
import { KEYWORD_NAMES } from './keywordNames';

interface OptionalAbilityDialogProps {
  sourceName?: string | undefined;
  ability?: AskerText | undefined;
  skipsStep?: boolean | undefined;
  onAnswer: (accept: boolean) => void;
}

function question(
  sourceName: string | undefined,
  abilityText: string | undefined,
  skipsStep: boolean,
): string {
  if (skipsStep) return 'Skip the step?';
  if (!sourceName) return 'Do it?';
  if (abilityText === KEYWORD_NAMES.soulbond) return `Pair ${sourceName} with another creature?`;
  return `Do what ${sourceName} says?`;
}

export function OptionalAbilityDialog({
  sourceName,
  ability,
  skipsStep = false,
  onAnswer,
}: OptionalAbilityDialogProps) {
  const asked = ability?.text.endsWith('?') ? ability.text : undefined;
  return (
    <TableDialog
      title={sourceName ? `Optional: ${sourceName}` : 'Optional ability'}
      subtitle={
        skipsStep
          ? 'You may skip this step before it begins.'
          : (asked ?? 'You may do this when the ability resolves.')
      }
      ability={asked ? undefined : ability}
      className="optional-ability-dialog"
    >
      <div className="modal-foot">
        {!asked && (
          <span className="modal-hint modal-note" role="status">
            {question(sourceName, ability?.text, skipsStep)}
          </span>
        )}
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

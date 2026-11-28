import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { FaceOption } from '../../generated/FaceOption';
import { formatCardText } from './abilitySummary';
import { formatManaCost } from './manaCost';
import { TableDialog } from './TableDialog';

export interface FaceChoiceDialogProps {
  /** The available face or casting options for the card. */
  options: FaceOption[];
  /** The name of the card or spell whose face is being chosen. */
  sourceName?: string | undefined;
  onConfirm: (choiceIndex: number) => void;
  /** Stops casting the spell or leaves the dialog. */
  onCancel?: (() => void) | undefined;
}

/**
 * Asks which face or characteristics of a multi-face, adventure, prototype,
 * or split card to cast or play (rule 709, 712, 715, 718).
 */
export function FaceChoiceDialog({
  options,
  sourceName,
  onConfirm,
  onCancel,
}: FaceChoiceDialogProps) {
  const [selected, setSelected] = useState<number | null>(null);

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (selected !== null) {
      onConfirm(selected);
    }
  };

  return (
    <TableDialog
      title={sourceName ? `Choose face: ${sourceName}` : 'Choose face'}
      subtitle="Choose which face or characteristics to cast or play."
      className="face-choice-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        <div className="choice-list" role="radiogroup" aria-label="Faces">
          {options.map((opt, index) => {
            const isSelected = selected === index;
            const costStr = opt.manaCost
              ? formatManaCost(opt.manaCost)
              : opt.isLand
                ? 'Land'
                : null;
            return (
              <button
                key={index}
                type="button"
                className={isSelected ? 'choice-card selected' : 'choice-card'}
                role="radio"
                aria-checked={isSelected}
                data-autofocus={index === 0 ? true : undefined}
                onClick={() => {
                  setSelected(index);
                }}
                onDoubleClick={() => {
                  onConfirm(index);
                }}
              >
                <span className="choice-mark" aria-hidden="true">
                  {isSelected ? '◉' : '○'}
                </span>
                <span className="choice-text">
                  <span className="face-option-name">{formatCardText(opt.name, sourceName)}</span>
                  {costStr && <span className="face-option-cost">{costStr}</span>}
                </span>
              </button>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            {selected === null ? 'Select an option to confirm.' : ''}
          </span>
          <span className="table-dialog-buttons">
            {onCancel && (
              <button type="button" className="btn2" onClick={onCancel}>
                Cancel
              </button>
            )}
            <button
              type="submit"
              className="btn2 pri"
              data-space-primary=""
              data-sound="confirm"
              disabled={selected === null}
            >
              Confirm
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

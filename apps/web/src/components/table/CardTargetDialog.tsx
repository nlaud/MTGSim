import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import { CardChoice } from './CardChoice';
import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';

export interface CardTargetOption {
  /** The group id of the card that can be targeted. */
  id: number;
  name: string;
  imageUrl?: string | null | undefined;
  /** Says where the card is, such as whose graveyard, when its name alone does not tell. */
  detail?: string;
}

export interface CardTargetDialogProps {
  /** The cards in graveyards or other hidden-from-the-board places that can be chosen. */
  options: CardTargetOption[];
  /** Says what the spell or ability asks for. */
  prompt: string;
  /** The spell or ability that asks for the target, and its rules text. */
  ability?: AskerText | undefined;
  /** The cards that are the current targets of a copy, which choosing again leaves unchanged. */
  current?: readonly number[] | undefined;
  onConfirm: (id: number) => void;
  /** Present only when the engine lets the player undo the cast or activation. */
  onCancel?: (() => void) | undefined;
}

/**
 * Asks for a target that is a card outside the battlefield, such as one in a graveyard, which
 * has no tile to click on the table (rule 115.1). The game waits for the answer.
 */
export function CardTargetDialog({
  options,
  prompt,
  ability,
  current = [],
  onConfirm,
  onCancel,
}: CardTargetDialogProps) {
  const [selected, setSelected] = useState<number | null>(null);

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    const option = selected === null ? undefined : options[selected];
    if (option) onConfirm(option.id);
  };

  return (
    <TableDialog
      title="Choose a target"
      subtitle={prompt}
      ability={ability}
      className="card-pick-dialog card-target-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        <div className="card-choice-grid" role="radiogroup" aria-label="Cards to target">
          {options.map((opt, index) => (
            <CardChoice
              key={opt.id}
              name={opt.name}
              imageUrl={opt.imageUrl}
              role="radio"
              selected={selected === index}
              autoFocus={index === 0}
              detail={
                <>
                  {current.includes(opt.id) ? ' (current target)' : ''}
                  {opt.detail ? (
                    <>
                      {' '}
                      <span className="choice-detail">{opt.detail}</span>
                    </>
                  ) : null}
                </>
              }
              onClick={() => {
                setSelected(index);
              }}
              onDoubleClick={() => {
                onConfirm(opt.id);
              }}
            />
          ))}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            {selected === null ? 'Select a card.' : ''}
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
              Choose
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

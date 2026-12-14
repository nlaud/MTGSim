import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import { CardChoice } from './CardChoice';
import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';

export interface CardTargetOption {
  id: number;
  name: string;
  imageUrl?: string | null | undefined;
  detail?: string;
}

export interface CardTargetDialogProps {
  options: CardTargetOption[];
  prompt: string;
  ability?: AskerText | undefined;
  current?: readonly number[] | undefined;
  onConfirm: (id: number) => void;
  onCancel?: (() => void) | undefined;
}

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

import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import { TableDialog } from './TableDialog';

export interface LegendChoiceOption {
  /** The group id of a pile of the legendary permanent. */
  id: number;
  /** What tells this pile apart from the others, such as "3/3, tapped". */
  detail: string;
}

export interface LegendChoiceDialogProps {
  /** The name the legendary permanents share. */
  name: string;
  options: LegendChoiceOption[];
  /** Keeps one object of the pile chosen. */
  onConfirm: (keep: number) => void;
}

/**
 * The legend rule: the player controls two or more legendary permanents with the same name,
 * keeps one, and the others go to the graveyard (rule 704.5j). The game waits for the answer.
 */
export function LegendChoiceDialog({ name, options, onConfirm }: LegendChoiceDialogProps) {
  const [selected, setSelected] = useState<number | null>(null);

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    const option = selected === null ? undefined : options[selected];
    if (option) onConfirm(option.id);
  };

  return (
    <TableDialog
      title={`Legend rule: ${name}`}
      subtitle={`You control more than one ${name}. Keep one; the others go to the graveyard.`}
      className="legend-choice-dialog"
    >
      <form onSubmit={submit}>
        <div className="choice-list" role="radiogroup" aria-label={`${name} to keep`}>
          {options.map((opt, index) => {
            const on = selected === index;
            return (
              <button
                key={opt.id}
                type="button"
                className={on ? 'choice-card selected' : 'choice-card'}
                role="radio"
                aria-checked={on}
                data-autofocus={index === 0 ? true : undefined}
                onClick={() => {
                  setSelected(index);
                }}
                onDoubleClick={() => {
                  onConfirm(opt.id);
                }}
              >
                <span className="choice-mark" aria-hidden="true">
                  {on ? '◉' : '○'}
                </span>
                <span className="choice-text">
                  {name}
                  {opt.detail ? (
                    <>
                      {' '}
                      <span className="choice-detail">{opt.detail}</span>
                    </>
                  ) : null}
                </span>
              </button>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            {selected === null ? 'Select the one to keep.' : ''}
          </span>
          <span className="table-dialog-buttons">
            <button
              type="submit"
              className="btn2 pri"
              data-space-primary=""
              data-sound="confirm"
              disabled={selected === null}
            >
              Keep
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

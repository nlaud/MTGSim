import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';

export interface CopyChoiceOption {
  /** The group id of the permanent that can be copied. */
  id: number;
  name: string;
}

export interface CopyChoiceDialogProps {
  /** The permanents the entering permanent may copy. */
  options: CopyChoiceOption[];
  /** The name of the permanent that is entering. */
  sourceName?: string | undefined;
  /** The spell or ability that asks, with its rules text. */
  ability?: AskerText | undefined;
  /** Chooses the permanent to copy, or `null` to enter as itself. */
  onConfirm: (choice: number | null) => void;
}

/**
 * Asks what a permanent that "may enter as a copy" copies (rule 614.12). The game waits for
 * the answer, so the dialog offers every candidate and a way to decline.
 */
export function CopyChoiceDialog({
  options,
  sourceName,
  ability,
  onConfirm,
}: CopyChoiceDialogProps) {
  const [selected, setSelected] = useState<number | null>(null);

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (selected !== null) onConfirm(options[selected]?.id ?? null);
  };

  return (
    <TableDialog
      title={sourceName ? `Copy: ${sourceName}` : 'Choose what to copy'}
      subtitle="Choose a permanent to enter as a copy of, or enter as itself."
      ability={ability}
      className="copy-choice-dialog"
    >
      <form onSubmit={submit}>
        <div className="choice-list" role="radiogroup" aria-label="Permanents to copy">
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
                <span className="choice-text">{opt.name}</span>
              </button>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            {selected === null ? 'Select a permanent to copy.' : ''}
          </span>
          <span className="table-dialog-buttons">
            <button
              type="button"
              className="btn2"
              data-sound="confirm"
              onClick={() => {
                onConfirm(null);
              }}
            >
              Don&apos;t copy
            </button>
            <button
              type="submit"
              className="btn2 pri"
              data-space-primary=""
              data-sound="confirm"
              disabled={selected === null}
            >
              Copy
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

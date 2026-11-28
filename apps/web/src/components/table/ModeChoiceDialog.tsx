import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import { formatCardText } from './abilitySummary';
import { modeRule } from './modeRule';
import { TableDialog } from './TableDialog';

interface ModeChoiceDialogProps {
  /** What each mode does, in the order the card lists them. */
  modes: string[];
  minModes: number;
  maxModes: number;
  /** The modes with a legal target; the others cannot be chosen (rules 700.2a, 601.2c). */
  legalModes?: number[] | undefined;
  /** The name of the spell or ability that has the modes. */
  sourceName?: string | undefined;
  onConfirm: (modes: number[]) => void;
  /** Stops casting the spell. */
  onCancel?: (() => void) | undefined;
}

/**
 * Asks which modes of a modal spell or ability to use (rule 700.2). The game waits for the
 * answer, so the dialog can only be left by cancelling the cast.
 */
export function ModeChoiceDialog({
  modes,
  minModes,
  maxModes,
  legalModes,
  sourceName,
  onConfirm,
  onCancel,
}: ModeChoiceDialogProps) {
  const [picked, setPicked] = useState<number[]>([]);
  const single = maxModes === 1;
  const ready = picked.length >= minModes && picked.length <= maxModes;
  const atMax = picked.length >= maxModes;

  const toggle = (index: number) => {
    setPicked((prev) => {
      if (prev.includes(index)) return prev.filter((i) => i !== index);
      if (single) return [index];
      return prev.length >= maxModes ? prev : [...prev, index];
    });
  };

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    // The modes of a card are used in the order it lists them (rule 700.2d).
    if (ready) onConfirm([...picked].sort((a, b) => a - b));
  };

  const rule = modeRule(minModes, maxModes, modes.length);
  return (
    <TableDialog
      title={sourceName ? `Modes: ${sourceName}` : 'Choose modes'}
      subtitle={rule}
      className="mode-choice-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        <div className="choice-list" role={single ? 'radiogroup' : 'group'} aria-label="Modes">
          {modes.map((description, index) => {
            const on = picked.includes(index);
            const illegal = legalModes !== undefined && !legalModes.includes(index);
            const locked = illegal || (!on && !single && atMax);
            return (
              <button
                key={index}
                type="button"
                className={on ? 'choice-card selected' : 'choice-card'}
                role={single ? 'radio' : 'checkbox'}
                aria-checked={on}
                disabled={locked}
                data-autofocus={index === 0 ? true : undefined}
                onClick={() => {
                  toggle(index);
                }}
                onDoubleClick={() => {
                  if (single && minModes <= 1) onConfirm([index]);
                }}
              >
                <span className="choice-mark" aria-hidden="true">
                  {single ? (on ? '◉' : '○') : on ? '☑' : '☐'}
                </span>
                <span className="choice-text">{formatCardText(description, sourceName)}</span>
              </button>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            {ready ? '' : `${rule}.`}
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
              disabled={!ready}
            >
              Confirm
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

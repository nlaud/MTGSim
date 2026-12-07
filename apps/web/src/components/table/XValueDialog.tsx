import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { Qty } from '../../generated/Qty';
import { formatQty, parseCount } from '../cardStackUtils';
import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';

interface XValueDialogProps {
  /** The smallest value of X the game allows. */
  min: Qty;
  /** The largest value of X, or null when there is no limit. */
  max: Qty | null;
  /** The name of the spell or ability with X in its cost. */
  sourceName?: string | undefined;
  /** The spell or ability that asks, with its rules text. */
  ability?: AskerText | undefined;
  /** The amount is life that a permanent pays as it enters, not a value of X (rule 607.2g). */
  paysLife?: boolean | undefined;
  onConfirm: (x: Qty) => void;
  /** Stops casting the spell. */
  onCancel?: (() => void) | undefined;
}

/**
 * Asks for the value of X (rule 107.3). The number can be as large as the game allows, so it
 * is read as a whole number of any size, and shown with digit grouping.
 */
export function XValueDialog({
  min,
  max,
  sourceName,
  ability,
  paysLife = false,
  onConfirm,
  onCancel,
}: XValueDialogProps) {
  const [text, setText] = useState(formatQty(min));
  const lowest = BigInt(min);
  const highest = max === null ? null : BigInt(max);
  const value = parseCount(text);
  const valid = value !== null && value >= lowest && (highest === null || value <= highest);

  const range =
    highest === null
      ? `Any whole number from ${formatQty(min)}.`
      : `A whole number from ${formatQty(min)} to ${formatQty(max ?? '0')}.`;

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (valid) onConfirm(value.toString());
  };

  return (
    <TableDialog
      title={
        paysLife
          ? sourceName
            ? `Pay life: ${sourceName}`
            : 'Pay life'
          : sourceName
            ? `Choose X: ${sourceName}`
            : 'Choose X'
      }
      subtitle={paysLife ? 'How much life to pay as it enters.' : 'The value of X in the cost.'}
      ability={ability}
      className="x-value-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        <label className="table-dialog-label" htmlFor="x-value">
          {paysLife ? 'Life' : 'X'}
        </label>
        <input
          id="x-value"
          className="table-dialog-input x-input"
          inputMode="numeric"
          autoComplete="off"
          value={text}
          aria-invalid={!valid}
          data-autofocus
          onFocus={(e) => {
            e.currentTarget.select();
          }}
          onChange={(e) => {
            setText(e.target.value);
          }}
        />
        {/* A long number is shown with digit grouping, wrapped to fit the window. */}
        <output className="x-preview" htmlFor="x-value">
          {valid ? `${paysLife ? 'Pay' : 'X ='} ${formatQty(value.toString())}` : range}
        </output>
        <div className="modal-foot">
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
              disabled={!valid}
            >
              Confirm
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

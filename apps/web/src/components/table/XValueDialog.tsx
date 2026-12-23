import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { Qty } from '../../generated/Qty';
import { formatQty, parseCount } from '../cardStackUtils';
import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';

interface XValueDialogProps {
  min: Qty;
  max: Qty | null;
  sourceName?: string | undefined;
  ability?: AskerText | undefined;
  paysLife?: boolean | undefined;
  assists?: string | undefined;
  onConfirm: (x: Qty) => void;
  onCancel?: (() => void) | undefined;
}

export function XValueDialog({
  min,
  max,
  sourceName,
  ability,
  paysLife = false,
  assists,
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

  const pays = paysLife || assists !== undefined;
  const question = assists !== undefined ? 'Assist' : paysLife ? 'Pay life' : 'Choose X';

  return (
    <TableDialog
      title={sourceName ? `${question}: ${sourceName}` : question}
      subtitle={
        assists !== undefined
          ? `How much generic mana to pay for the spell of ${assists}. You may pay 0.`
          : paysLife
            ? 'How much life to pay as it enters.'
            : 'The value of X in the cost.'
      }
      ability={ability}
      className="x-value-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        <label className="table-dialog-label" htmlFor="x-value">
          {assists !== undefined ? 'Mana' : paysLife ? 'Life' : 'X'}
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
        <output className="x-preview" htmlFor="x-value">
          {valid ? `${pays ? 'Pay' : 'X ='} ${formatQty(value.toString())}` : range}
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

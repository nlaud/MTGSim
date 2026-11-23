import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { GroupId } from '../../generated/GroupId';
import type { Qty } from '../../generated/Qty';
import { formatQty, parseCount } from '../cardStackUtils';
import { TableDialog } from './TableDialog';

interface CrewChoiceDialogProps {
  /** The creatures that can crew, each a pile with the number it holds and the power of one. */
  options: [GroupId, Qty, number][];
  /** The power the tapped creatures need together. */
  power: number;
  nameOf: (id: GroupId) => string;
  /** The name of the Vehicle. */
  vehicleName?: string | undefined;
  onConfirm: (choices: [GroupId, Qty][]) => void;
  /** Stops the activation. */
  onCancel?: (() => void) | undefined;
}

/**
 * Asks which creatures to tap to crew a Vehicle (rule 702.122a). The creatures need a total
 * power of at least the crew number. A pile of identical creatures is one row with a number.
 */
export function CrewChoiceDialog({
  options,
  power,
  nameOf,
  vehicleName,
  onConfirm,
  onCancel,
}: CrewChoiceDialogProps) {
  const [texts, setTexts] = useState<Record<number, string>>({});
  const amountOf = (id: GroupId, max: bigint): bigint | null => {
    const text = texts[id] ?? '0';
    const n = text.trim() === '' ? 0n : parseCount(text);
    return n === null || n > max ? null : n;
  };
  const rows = options.map(([id, qty, each]) => ({
    id,
    each: BigInt(each),
    amount: amountOf(id, BigInt(qty)),
  }));
  const allValid = rows.every((row) => row.amount !== null);
  const total = rows.reduce<bigint>((sum, row) => sum + (row.amount ?? 0n) * row.each, 0n);
  const needed = BigInt(power);
  const ready = allValid && total >= needed;

  const set = (id: GroupId, value: bigint) => {
    setTexts((prev) => ({ ...prev, [id]: formatQty(value.toString()) }));
  };

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (!ready) return;
    const choices: [GroupId, Qty][] = [];
    for (const row of rows) {
      if (row.amount !== null && row.amount > 0n) choices.push([row.id, row.amount.toString()]);
    }
    onConfirm(choices);
  };

  return (
    <TableDialog
      title={vehicleName ? `Crew ${power.toString()}: ${vehicleName}` : `Crew ${power.toString()}`}
      subtitle={`Tap creatures with total power ${power.toString()} or more.`}
      className="sacrifice-choice-dialog crew-choice-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        <div className="sacrifice-list">
          {options.map(([id, qty, each], i) => {
            const max = BigInt(qty);
            const amount = rows[i]?.amount ?? null;
            const name = nameOf(id);
            const single = max === 1n;
            return (
              <div key={id} className="sacrifice-row" data-group-id={id.toString()}>
                <label className="sacrifice-name" htmlFor={`crew-${id.toString()}`}>
                  <span className="sacrifice-title">{name}</span>
                  <span className="sacrifice-pile">
                    {single ? '' : `pile of ${formatQty(qty)}, `}power {each.toString()}
                  </span>
                </label>
                {single ? (
                  <button
                    id={`crew-${id.toString()}`}
                    type="button"
                    role="checkbox"
                    aria-checked={amount === 1n}
                    aria-label={`Tap ${name}`}
                    className={amount === 1n ? 'btn2 sacrifice-toggle on' : 'btn2 sacrifice-toggle'}
                    data-autofocus={i === 0 ? true : undefined}
                    onClick={() => {
                      set(id, amount === 1n ? 0n : 1n);
                    }}
                  >
                    {amount === 1n ? 'Tapped' : 'Tap'}
                  </button>
                ) : (
                  <div className="sacrifice-qty">
                    <button
                      type="button"
                      className="btn2 step"
                      aria-label={`One less ${name}`}
                      disabled={amount === null || amount <= 0n}
                      onClick={() => {
                        if (amount !== null) set(id, amount - 1n);
                      }}
                    >
                      -
                    </button>
                    <input
                      id={`crew-${id.toString()}`}
                      aria-label={`Quantity of ${name}`}
                      className="table-dialog-input count"
                      inputMode="numeric"
                      autoComplete="off"
                      value={texts[id] ?? '0'}
                      aria-invalid={amount === null}
                      data-autofocus={i === 0 ? true : undefined}
                      onFocus={(e) => {
                        e.currentTarget.select();
                      }}
                      onChange={(e) => {
                        setTexts((prev) => ({ ...prev, [id]: e.target.value }));
                      }}
                    />
                    <button
                      type="button"
                      className="btn2 step"
                      aria-label={`One more ${name}`}
                      disabled={amount === null || amount >= max}
                      onClick={() => {
                        if (amount !== null) set(id, amount + 1n);
                      }}
                    >
                      +
                    </button>
                  </div>
                )}
              </div>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className={ready ? 'color-count-left' : 'color-count-left over'} role="status">
            {`Power ${formatQty(total.toString())} of ${needed.toString()}`}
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
              Crew
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

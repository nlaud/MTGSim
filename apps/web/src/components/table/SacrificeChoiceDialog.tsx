import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { GroupId } from '../../generated/GroupId';
import type { Qty } from '../../generated/Qty';
import { formatQty, parseCount } from '../cardStackUtils';
import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';

interface SacrificeChoiceDialogProps {
  /** The permanents that can be sacrificed, each a pile with the number it holds. */
  options: [GroupId, Qty][];
  /** How many permanents the cost sacrifices in all. */
  count: Qty;
  nameOf: (id: GroupId) => string;
  /** The name of the spell or ability that has the cost. */
  sourceName?: string | undefined;
  /** The spell or ability that asks, with its rules text. */
  ability?: AskerText | undefined;
  onConfirm: (choices: [GroupId, Qty][]) => void;
  /** Stops casting the spell. */
  onCancel?: (() => void) | undefined;
}

/**
 * Asks which permanents to sacrifice for a cost (rule 118.3). A pile of identical permanents
 * is one row with a number, so a cost can take any part of a pile.
 */
export function SacrificeChoiceDialog({
  options,
  count,
  nameOf,
  sourceName,
  ability,
  onConfirm,
  onCancel,
}: SacrificeChoiceDialogProps) {
  const total = BigInt(count);
  const [texts, setTexts] = useState<Record<number, string>>({});
  const amountOf = (id: GroupId, max: bigint): bigint | null => {
    const text = texts[id] ?? '0';
    const n = text.trim() === '' ? 0n : parseCount(text);
    return n === null || n > max ? null : n;
  };
  const rows = options.map(([id, qty]) => ({ id, amount: amountOf(id, BigInt(qty)) }));
  const amounts = rows.map((row) => row.amount);
  const allValid = amounts.every((a) => a !== null);
  const chosen = amounts.reduce<bigint>((sum, a) => sum + (a ?? 0n), 0n);
  const remaining = total - chosen;
  const ready = allValid && remaining === 0n;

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

  const what = total === 1n ? 'a permanent' : `${formatQty(count)} permanents`;
  return (
    <TableDialog
      title={sourceName ? `Sacrifice: ${sourceName}` : 'Choose what to sacrifice'}
      subtitle={`Sacrifice ${what} as a cost.`}
      ability={ability}
      className="sacrifice-choice-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        <div className="sacrifice-list">
          {options.map(([id, qty], i) => {
            const max = BigInt(qty);
            const amount = amounts[i] ?? null;
            const name = nameOf(id);
            const single = max === 1n;
            return (
              <div key={id} className="sacrifice-row" data-group-id={id.toString()}>
                <label className="sacrifice-name" htmlFor={`sacrifice-${id.toString()}`}>
                  <span className="sacrifice-title">{name}</span>
                  {!single && <span className="sacrifice-pile">pile of {formatQty(qty)}</span>}
                </label>
                {single ? (
                  <button
                    id={`sacrifice-${id.toString()}`}
                    type="button"
                    role="checkbox"
                    aria-checked={amount === 1n}
                    aria-label={`Sacrifice ${name}`}
                    className={amount === 1n ? 'btn2 sacrifice-toggle on' : 'btn2 sacrifice-toggle'}
                    data-autofocus={i === 0 ? true : undefined}
                    disabled={amount !== 1n && remaining <= 0n}
                    onClick={() => {
                      set(id, amount === 1n ? 0n : 1n);
                    }}
                  >
                    {amount === 1n ? 'Sacrificed' : 'Sacrifice'}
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
                      id={`sacrifice-${id.toString()}`}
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
                      disabled={amount === null || remaining <= 0n || amount >= max}
                      onClick={() => {
                        if (amount !== null) set(id, amount + 1n);
                      }}
                    >
                      +
                    </button>
                    <button
                      type="button"
                      className="btn2"
                      aria-label={`Rest as ${name}`}
                      disabled={amount === null || remaining <= 0n || amount >= max}
                      onClick={() => {
                        if (amount !== null) {
                          const room = max - amount;
                          set(id, amount + (remaining < room ? remaining : room));
                        }
                      }}
                    >
                      Rest
                    </button>
                  </div>
                )}
              </div>
            );
          })}
        </div>
        <div className="modal-foot">
          <span
            className={remaining < 0n ? 'color-count-left over' : 'color-count-left'}
            role="status"
          >
            {remaining < 0n
              ? `${formatQty((-remaining).toString())} too many`
              : `${formatQty(chosen.toString())} of ${formatQty(count)} chosen`}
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
              Sacrifice
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

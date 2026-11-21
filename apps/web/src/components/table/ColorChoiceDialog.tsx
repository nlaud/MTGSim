import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { ChoiceMode } from '../../generated/ChoiceMode';
import type { ManaColor } from '../../generated/ManaColor';
import type { Qty } from '../../generated/Qty';
import { formatQty, parseCount } from '../cardStackUtils';
import { TableDialog } from './TableDialog';

const NAME: Record<ManaColor, string> = {
  white: 'White',
  blue: 'Blue',
  black: 'Black',
  red: 'Red',
  green: 'Green',
  colorless: 'Colorless',
};

const LETTER: Record<ManaColor, string> = {
  white: 'W',
  blue: 'U',
  black: 'B',
  red: 'R',
  green: 'G',
  colorless: 'C',
};

function ManaPip({ color }: { color: ManaColor }) {
  return (
    <span className={`mana-pip mana-pip-${color}`} aria-hidden="true">
      {LETTER[color]}
    </span>
  );
}

interface ColorChoiceDialogProps {
  options: ManaColor[];
  amount: Qty;
  mode: ChoiceMode;
  onConfirm: (choices: [ManaColor, Qty][]) => void;
}

/**
 * Asks which colors of mana to add (rule 106.1).
 * The game waits for the answer, so the dialog has no cancel.
 */
export function ColorChoiceDialog({ options, amount, mode, onConfirm }: ColorChoiceDialogProps) {
  const total = BigInt(amount);
  const oneColor = mode === 'same' || total === 1n;
  const amountText = formatQty(amount);

  if (oneColor) {
    return (
      <TableDialog
        title="Choose a mana color"
        subtitle={total === 1n ? 'Add one mana.' : `Add ${amountText} mana of one color.`}
        className="color-choice-dialog"
      >
        <div className="color-pick-row">
          {options.map((color) => (
            <button
              key={color}
              type="button"
              className="color-pick"
              data-sound="confirm"
              onClick={() => {
                onConfirm([[color, amount]]);
              }}
            >
              <ManaPip color={color} />
              {NAME[color]}
            </button>
          ))}
        </div>
      </TableDialog>
    );
  }

  return <CombinationChoice options={options} total={total} onConfirm={onConfirm} />;
}

function CombinationChoice({
  options,
  total,
  onConfirm,
}: {
  options: ManaColor[];
  total: bigint;
  onConfirm: (choices: [ManaColor, Qty][]) => void;
}) {
  const [texts, setTexts] = useState<Partial<Record<ManaColor, string>>>({});
  const countOf = (color: ManaColor): bigint | null => {
    const text = texts[color] ?? '0';
    return text.trim() === '' ? 0n : parseCount(text);
  };
  const counts = options.map(countOf);
  const allValid = counts.every((c) => c !== null);
  const chosen = counts.reduce<bigint>((sum, c) => sum + (c ?? 0n), 0n);
  const remaining = total - chosen;
  const ready = allValid && remaining === 0n;

  const set = (color: ManaColor, value: bigint) => {
    setTexts((prev) => ({ ...prev, [color]: formatQty(value.toString()) }));
  };

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (!ready) return;
    const choices: [ManaColor, Qty][] = [];
    for (const color of options) {
      const c = countOf(color);
      if (c !== null && c > 0n) choices.push([color, c.toString()]);
    }
    onConfirm(choices);
  };

  return (
    <TableDialog
      title="Choose mana colors"
      subtitle={`Add ${formatQty(total.toString())} mana in any combination of colors.`}
      className="color-choice-dialog"
    >
      <form onSubmit={submit}>
        <div className="color-count-list">
          {options.map((color, i) => {
            const count = counts[i] ?? null;
            return (
              <div key={color} className="color-count-row">
                <label className="color-count-name" htmlFor={`mana-${color}`}>
                  <ManaPip color={color} />
                  {NAME[color]}
                </label>
                <button
                  type="button"
                  className="btn2 step"
                  aria-label={`One less ${NAME[color]}`}
                  disabled={count === null || count <= 0n}
                  onClick={() => {
                    if (count !== null) set(color, count - 1n);
                  }}
                >
                  -
                </button>
                <input
                  id={`mana-${color}`}
                  aria-label={NAME[color]}
                  className="table-dialog-input count"
                  inputMode="numeric"
                  autoComplete="off"
                  value={texts[color] ?? '0'}
                  aria-invalid={count === null}
                  data-autofocus={i === 0 ? true : undefined}
                  onFocus={(e) => {
                    e.currentTarget.select();
                  }}
                  onChange={(e) => {
                    setTexts((prev) => ({ ...prev, [color]: e.target.value }));
                  }}
                />
                <button
                  type="button"
                  className="btn2 step"
                  aria-label={`One more ${NAME[color]}`}
                  disabled={count === null || remaining <= 0n}
                  onClick={() => {
                    if (count !== null) set(color, count + 1n);
                  }}
                >
                  +
                </button>
                <button
                  type="button"
                  className="btn2"
                  aria-label={`Rest as ${NAME[color]}`}
                  disabled={count === null || remaining <= 0n}
                  onClick={() => {
                    if (count !== null) set(color, count + remaining);
                  }}
                >
                  Rest
                </button>
              </div>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className={remaining < 0n ? 'color-count-left over' : 'color-count-left'}>
            {remaining < 0n
              ? `${formatQty((-remaining).toString())} too many`
              : `${formatQty(remaining.toString())} left`}
          </span>
          <button
            type="submit"
            className="btn2 pri"
            data-space-primary=""
            data-sound="confirm"
            disabled={!ready}
          >
            Add mana
          </button>
        </div>
      </form>
    </TableDialog>
  );
}

import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { ManaColor } from '../../generated/ManaColor';
import type { Qty } from '../../generated/Qty';

interface ColorChoiceModalProps {
  options: ManaColor[];
  amount: Qty;
  onConfirm: (choices: [ManaColor, Qty][]) => void;
  onCancel?: () => void;
}

export function ColorChoiceModal({ options, amount, onConfirm }: ColorChoiceModalProps) {
  const totalNeeded = parseInt(amount, 10) || 1;
  const [counts, setCounts] = useState<Record<ManaColor, number>>(() => {
    const initial: Partial<Record<ManaColor, number>> = {};
    for (const opt of options) {
      initial[opt] = 0;
    }
    // If only one option, default all to it
    if (options.length === 1 && options[0]) {
      initial[options[0]] = totalNeeded;
    }
    return initial as Record<ManaColor, number>;
  });

  const currentTotal = Object.values(counts).reduce((a, b) => a + (b || 0), 0);

  const handleIncrement = (color: ManaColor) => {
    if (currentTotal < totalNeeded) {
      setCounts((prev) => ({ ...prev, [color]: (prev[color] || 0) + 1 }));
    }
  };

  const handleDecrement = (color: ManaColor) => {
    if ((counts[color] || 0) > 0) {
      setCounts((prev) => ({ ...prev, [color]: (prev[color] || 0) - 1 }));
    }
  };

  const handleQuickSingle = (color: ManaColor) => {
    if (totalNeeded === 1) {
      onConfirm([[color, '1']]);
    }
  };

  const handleSubmit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (currentTotal === totalNeeded) {
      const choices: [ManaColor, Qty][] = Object.entries(counts)
        .filter(([, count]) => (count || 0) > 0)
        .map(([color, count]) => [color as ManaColor, count.toString()]);
      onConfirm(choices);
    }
  };

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label="Choose mana color">
      <div className="modal-content color-choice-modal">
        <h3>Choose Mana Color</h3>
        <p className="color-choice-sub">
          Choose {totalNeeded} mana ({currentTotal}/{totalNeeded} selected):
        </p>
        <form onSubmit={handleSubmit}>
          <div className="color-options-list">
            {options.map((opt) => {
              const val = counts[opt] || 0;
              return (
                <div key={opt} className="color-option-row">
                  <button
                    type="button"
                    className={`mana-color-btn color-${opt.toLowerCase()}`}
                    onClick={() => {
                      if (totalNeeded === 1) {
                        handleQuickSingle(opt);
                      } else {
                        handleIncrement(opt);
                      }
                    }}
                    title={`Add 1 ${opt}`}
                  >
                    {opt}
                  </button>
                  {totalNeeded > 1 && (
                    <div className="counter-controls">
                      <button
                        type="button"
                        onClick={() => {
                          handleDecrement(opt);
                        }}
                        disabled={val <= 0}
                        aria-label={`Decrease ${opt}`}
                      >
                        -
                      </button>
                      <span className="count-val">{val}</span>
                      <button
                        type="button"
                        onClick={() => {
                          handleIncrement(opt);
                        }}
                        disabled={currentTotal >= totalNeeded}
                        aria-label={`Increase ${opt}`}
                      >
                        +
                      </button>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
          {totalNeeded > 1 && (
            <div className="modal-actions">
              <button type="submit" className="confirm-btn" disabled={currentTotal !== totalNeeded}>
                Confirm ({currentTotal}/{totalNeeded})
              </button>
            </div>
          )}
        </form>
      </div>
    </div>
  );
}

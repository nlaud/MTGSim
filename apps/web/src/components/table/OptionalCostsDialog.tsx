import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { ManaCost } from '../../generated/ManaCost';
import type { OptionalCost } from '../../generated/OptionalCost';
import type { AskerText } from './askerText';
import { costAction } from './describeCost';
import { DivisionStepper } from './DivisionStepper';
import { KEYWORD_NAMES } from './keywordNames';
import { addManaCosts, formatManaCost } from './manaCost';
import { TableDialog } from './TableDialog';

interface OptionalCostsDialogProps {
  mana: ManaCost;
  options: OptionalCost[];
  mayDecline: boolean;
  oneOnly: boolean;
  sourceName?: string | undefined;
  ability?: AskerText | undefined;
  onConfirm: (times: number[]) => void;
  onCancel?: (() => void) | undefined;
}

const RESULTS: Partial<Record<OptionalCost['keyword'], string>> = {
  entwine: 'You choose all modes of the spell.',
  offering: 'The mana cost of that permanent lowers the cost of the spell.',
  buyback: 'The card returns to your hand as it resolves.',
  kicker: 'The spell is kicked.',
  casualty: 'You copy the spell.',
  bargain: 'The spell is bargained.',
  gift: 'The opponent gets the gift, and the spell does more.',
  teamwork: 'The spell does more.',
  offspring: 'You create a 1/1 copy of the creature.',
  squad: 'You create a copy of the creature for each time you pay.',
  replicate: 'You copy the spell once for each time you pay.',
  multikicker: 'The spell is kicked once for each time you pay.',
};

export function OptionalCostsDialog({
  mana,
  options,
  mayDecline,
  oneOnly,
  sourceName,
  ability,
  onConfirm,
  onCancel,
}: OptionalCostsDialogProps) {
  const [times, setTimes] = useState<number[]>(() =>
    options.map(() => (!mayDecline && options.length === 1 ? 1 : 0)),
  );
  const pay = (index: number, count: number) => {
    setTimes((before) =>
      before.map((old, other) => (other === index ? count : oneOnly && count > 0 ? 0 : old)),
    );
  };
  const total = options.reduce(
    (sum, option, index) => addManaCosts(sum, option.mana, times[index] ?? 0),
    mana,
  );
  const pays = times.some((count) => count > 0);
  const valid = pays || mayDecline;
  const offers = options.some(
    (option, index) => option.keyword === 'offering' && (times[index] ?? 0) > 0,
  );
  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (valid) onConfirm(times);
  };

  return (
    <TableDialog
      title={sourceName ? `Additional costs: ${sourceName}` : 'Additional costs'}
      subtitle={
        options.length === 1
          ? 'You may pay this as you cast the spell.'
          : oneOnly
            ? 'You can pay one of these as you cast the spell.'
            : 'You may pay these as you cast the spell.'
      }
      ability={ability}
      className="optional-costs-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        <div className="choice-list" role="group" aria-label="Additional costs">
          {options.map((option, index) => {
            const count = times[index] ?? 0;
            const name = KEYWORD_NAMES[option.keyword];
            const text = (
              <span className="choice-text">
                <span className="optional-cost-name">
                  {name} -{' '}
                  {option.keyword === 'offering'
                    ? 'Sacrifice a permanent'
                    : costAction(option.cost)}
                </span>
                <span className="optional-cost-note">
                  {option.max === 0 ? 'You cannot pay this now.' : RESULTS[option.keyword]}
                </span>
              </span>
            );
            if (option.max > 1) {
              return (
                <div
                  key={index}
                  className={count > 0 ? 'choice-card stepped selected' : 'choice-card stepped'}
                >
                  {text}
                  <DivisionStepper
                    control={{
                      name,
                      amount: count,
                      canLess: count > 0,
                      canMore: count < option.max,
                      onLess: () => {
                        pay(index, count - 1);
                      },
                      onMore: () => {
                        pay(index, count + 1);
                      },
                    }}
                  />
                </div>
              );
            }
            return (
              <button
                key={index}
                type="button"
                className={count > 0 ? 'choice-card selected' : 'choice-card'}
                role="checkbox"
                aria-checked={count > 0}
                disabled={option.max === 0}
                onClick={() => {
                  pay(index, count > 0 ? 0 : 1);
                }}
              >
                <span className="choice-mark" aria-hidden="true">
                  {count > 0 ? '☑' : '☐'}
                </span>
                {text}
              </button>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className={valid ? 'modal-hint modal-note' : 'modal-hint'} role="status">
            {valid
              ? `Mana to pay: ${formatManaCost(total)}${offers ? ', less the mana cost of the permanent' : ''}`
              : 'Choose a cost to cast this spell.'}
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
              disabled={!valid}
            >
              {pays ? 'Cast and pay' : 'Cast without'}
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

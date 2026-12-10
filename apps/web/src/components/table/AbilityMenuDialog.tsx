import { useState } from 'react';
import type { ChangeEvent } from 'react';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import type { Qty } from '../../generated/Qty';
import { formatQty } from '../cardStackUtils';
import { CardActionList } from './CardActionList';
import type { CardAction } from './cardActions';
import { TableDialog } from './TableDialog';

interface AbilityMenuDialogProps {
  group: GroupView | Group;
  cardName: string;
  /** What the permanent can do, from `permanentActions`. */
  actions: readonly CardAction[];
  /** Does the action, with `qty` permanents of a pile. */
  onChoose: (action: CardAction, qty: Qty) => void;
  onClose: () => void;
}

/** Asks which of its actions a clicked permanent takes, and how many of a pile take it. */
export function AbilityMenuDialog({
  group,
  cardName,
  actions,
  onChoose,
  onClose,
}: AbilityMenuDialogProps) {
  const isPile = group.qty !== '1';
  const [qty, setQty] = useState('1');

  const handleQtyChange = (e: ChangeEvent<HTMLInputElement>) => {
    const raw = e.target.value.replace(/\D/g, '');
    if (raw === '') {
      setQty('');
      return;
    }
    // A pile can hold more than a number can count exactly, so the limit is checked as a BigInt.
    const max = BigInt(group.qty);
    const n = BigInt(raw);
    setQty((n < 1n ? 1n : n > max ? max : n).toString());
  };

  const choose = (action: CardAction) => {
    onChoose(action, isPile && qty !== '' ? qty : '1');
  };

  return (
    <TableDialog
      title={`Abilities: ${cardName}`}
      subtitle={isPile ? `Pile of ${formatQty(group.qty)} permanents` : ''}
      onCancel={onClose}
    >
      <div className="ability-menu">
        {isPile && (
          <div className="ability-qty-row">
            <label htmlFor="ability-pile-qty">Activate for quantity:</label>
            <input
              id="ability-pile-qty"
              type="text"
              inputMode="numeric"
              pattern="[0-9]*"
              value={qty}
              onChange={handleQtyChange}
              // A field left empty goes back to 1, so the number used is the one shown. A click
              // on an action blurs the field before it acts.
              onBlur={() => {
                if (qty === '') setQty('1');
              }}
              onKeyDown={(e) => {
                const first = actions.find((a) => a.isLegal);
                if (e.key === 'Enter' && first && qty !== '') {
                  e.preventDefault();
                  choose(first);
                }
              }}
              className="ability-qty-input"
              aria-label="Quantity to activate"
            />
            <span className="ability-qty-max">of {formatQty(group.qty)}</span>
          </div>
        )}
        <CardActionList actions={actions} noAutofocus={isPile} onChoose={choose} />
        <div className="modal-foot">
          <span className="table-dialog-buttons">
            <button type="button" className="btn2" onClick={onClose}>
              Cancel
              <kbd>Esc</kbd>
            </button>
          </span>
        </div>
      </div>
    </TableDialog>
  );
}

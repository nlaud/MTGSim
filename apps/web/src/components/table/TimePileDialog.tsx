import { useId, useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { Qty } from '../../generated/Qty';
import { formatQty, parseCount } from '../cardStackUtils';
import { TableDialog } from './TableDialog';
import type { TimeChange } from './timeTravelPick';

interface TimePileDialogProps {
  name: string;
  copies: Qty;
  initial?: TimeChange | undefined;
  onConfirm: (change: TimeChange) => void;
  onCancel: () => void;
}

export function TimePileDialog({
  name,
  copies,
  initial = { add: 0, remove: 0 },
  onConfirm,
  onCancel,
}: TimePileDialogProps) {
  const id = useId();
  const [addText, setAddText] = useState(initial.add.toString());
  const [removeText, setRemoveText] = useState(initial.remove.toString());
  const add = parseCount(addText);
  const remove = parseCount(removeText);
  const valid = add !== null && remove !== null && add + remove <= BigInt(copies);

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (valid) onConfirm({ add: Number(add), remove: Number(remove) });
  };

  const rows = [
    { key: 'add', label: 'Add a time counter to', text: addText, set: setAddText, other: remove },
    {
      key: 'remove',
      label: 'Remove a time counter from',
      text: removeText,
      set: setRemoveText,
      other: add,
    },
  ];

  return (
    <TableDialog
      title={`Time travel: ${name}`}
      className="pile-quantity-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        {rows.map((row, index) => (
          <div key={row.key}>
            <label className="table-dialog-label" htmlFor={`${id}-${row.key}`}>
              {row.label}
            </label>
            <div className="pile-qty-row">
              <input
                id={`${id}-${row.key}`}
                className="table-dialog-input"
                inputMode="numeric"
                autoComplete="off"
                value={row.text}
                aria-invalid={!valid}
                data-autofocus={index === 0 ? true : undefined}
                onFocus={(e) => {
                  e.currentTarget.select();
                }}
                onChange={(e) => {
                  row.set(e.target.value);
                }}
              />
              <span className="pile-qty-of">of {formatQty(copies)}</span>
              <button
                type="button"
                className="btn2"
                aria-label={`${row.label} the rest`}
                onClick={() => {
                  const rest = BigInt(copies) - (row.other ?? 0n);
                  row.set((rest > 0n ? rest : 0n).toString());
                }}
              >
                Rest
              </button>
            </div>
          </div>
        ))}
        <div className="modal-foot">
          <span className="modal-hint" role="status">
            {valid ? '' : `Enter whole numbers, ${formatQty(copies)} at most together.`}
          </span>
          <span className="table-dialog-buttons">
            <button type="button" className="btn2" onClick={onCancel}>
              Cancel
            </button>
            <button
              type="submit"
              className="btn2 pri"
              data-space-primary=""
              data-sound="confirm"
              disabled={!valid}
            >
              Choose
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

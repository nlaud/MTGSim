import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { AttackTarget } from '../../generated/AttackTarget';
import type { Qty } from '../../generated/Qty';
import { formatQty, parseCount } from '../cardStackUtils';
import { TableDialog } from './TableDialog';

interface PileQuantityDialogProps {
  /** What the pile does, such as "Attack" or "Block". */
  verb: string;
  /** The pile's card name. */
  groupName: string;
  /** What the pile acts on, such as the name of the attacker it blocks. */
  objectName?: string;
  maxQty: Qty;
  initialQty?: Qty;
  /** The targets the pile can attack. A choice appears only when there is more than one. */
  defenders?: AttackTarget[];
  playerNames?: string[];
  /** The name of a planeswalker or battle by its group, to say which one is attacked. */
  defenderName?: ((groupId: number) => string | undefined) | undefined;
  /** The confirm button for a valid count, such as "Sacrifice 2"; "{verb} with {count}" otherwise. */
  confirmLabel?: ((count: string) => string) | undefined;
  onConfirm: (qty: Qty, defender: AttackTarget) => void;
  onCancel: () => void;
}

/** Asks how many objects of a counted pile attack or block. */
export function PileQuantityDialog({
  verb,
  groupName,
  objectName,
  maxQty,
  initialQty,
  defenders = [],
  playerNames = [],
  defenderName,
  confirmLabel,
  onConfirm,
  onCancel,
}: PileQuantityDialogProps) {
  const [text, setText] = useState(formatQty(initialQty ?? maxQty));
  const [defenderIndex, setDefenderIndex] = useState<number>(0);
  const max = BigInt(maxQty);
  const count = parseCount(text);
  const valid = count !== null && count >= 1n && count <= max;

  const target = defenders[defenderIndex] ?? defenders[0] ?? { kind: 'player', value: 0 };

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (valid) onConfirm(count.toString(), target);
  };

  const title = objectName ? `${verb} ${objectName}` : `${verb} with ${groupName}`;
  const defenderLabel = (d: AttackTarget) => {
    if (d.kind === 'player') {
      return playerNames[d.value] ?? `Seat ${(d.value + 1).toString()}`;
    }
    const name = defenderName?.(d.value) ?? `Group ${d.value.toString()}`;
    return d.kind === 'planeswalker' ? `${name} (planeswalker)` : `${name} (battle)`;
  };

  return (
    <TableDialog title={title} className="pile-quantity-dialog" onCancel={onCancel}>
      <form onSubmit={submit}>
        <label className="table-dialog-label" htmlFor="pile-qty">
          How many {groupName}
        </label>
        <div className="pile-qty-row">
          <input
            id="pile-qty"
            className="table-dialog-input"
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
          <span className="pile-qty-of">of {formatQty(maxQty)}</span>
          <button
            type="button"
            className="btn2"
            onClick={() => {
              setText(formatQty(maxQty));
            }}
          >
            All
          </button>
        </div>

        {defenders.length > 1 && (
          <>
            <label className="table-dialog-label" htmlFor="pile-defender">
              Defending player or permanent
            </label>
            <select
              id="pile-defender"
              className="table-dialog-input"
              value={defenderIndex}
              onChange={(e) => {
                setDefenderIndex(parseInt(e.target.value, 10));
              }}
            >
              {defenders.map((d, idx) => (
                <option key={idx} value={idx}>
                  {defenderLabel(d)}
                </option>
              ))}
            </select>
          </>
        )}

        <div className="modal-foot">
          <span className="modal-hint" role="status">
            {valid ? '' : `Enter a whole number from 1 to ${formatQty(maxQty)}.`}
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
              {valid
                ? (confirmLabel?.(formatQty(count.toString())) ??
                  `${verb} with ${formatQty(count.toString())}`)
                : verb}
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { BlockAssignment } from '../../generated/BlockAssignment';
import type { Qty } from '../../generated/Qty';
import { formatQty, parseCount } from '../cardStackUtils';
import { TableDialog } from './TableDialog';

interface BlockAssignDialogProps {
  blockerName: string;
  attackerName: string;
  /** Blockers of the pile that do not block yet. */
  freeBlockers: Qty;
  /** Attackers of the pile that the block can still cover. One means a single attacker. */
  attackers: Qty;
  onConfirm: (counts: Pick<BlockAssignment, 'blockers' | 'attackers'>) => void;
  onCancel: () => void;
}

/**
 * Asks how a pile of blockers blocks: how many attackers of the attacking pile it blocks, and
 * how many blockers go on each of them. Against a single attacker only the blocker count is
 * asked.
 */
export function BlockAssignDialog({
  blockerName,
  attackerName,
  freeBlockers,
  attackers,
  onConfirm,
  onCancel,
}: BlockAssignDialogProps) {
  const free = BigInt(freeBlockers);
  const pile = BigInt(attackers);
  const single = pile <= 1n;
  // A single attacker takes every free blocker. A pile takes one blocker on as many attackers
  // as there are blockers for.
  const [countText, setCountText] = useState(formatQty((pile < free ? pile : free).toString()));
  const [eachText, setEachText] = useState(formatQty(single ? freeBlockers : '1'));

  const count = single ? 1n : parseCount(countText);
  const each = parseCount(eachText);
  const total = count !== null && each !== null ? count * each : null;
  const countOk = count !== null && count >= 1n && count <= pile;
  const eachOk = each !== null && each >= 1n;
  const valid = countOk && eachOk && total !== null && total <= free;

  let hint = '';
  if (!single && !countOk) {
    hint = `Enter a whole number of ${attackerName} from 1 to ${formatQty(attackers)}.`;
  } else if (!eachOk) {
    hint = `Enter a whole number of ${blockerName} of 1 or more.`;
  } else if (!valid) {
    hint = `That needs ${formatQty((total ?? 0n).toString())} ${blockerName}, and ${formatQty(freeBlockers)} are free.`;
  } else if (!single) {
    hint = `Uses ${formatQty(total.toString())} of ${formatQty(freeBlockers)} ${blockerName}.`;
  }

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (valid) onConfirm({ blockers: total.toString(), attackers: count.toString() });
  };

  const field = (
    id: string,
    label: string,
    text: string,
    setText: (t: string) => void,
    ok: boolean,
    max: Qty,
    autofocus: boolean,
  ) => (
    <>
      <label className="table-dialog-label" htmlFor={id}>
        {label}
      </label>
      <div className="pile-qty-row">
        <input
          id={id}
          className="table-dialog-input"
          inputMode="numeric"
          autoComplete="off"
          value={text}
          aria-invalid={!ok}
          data-autofocus={autofocus ? '' : undefined}
          onFocus={(e) => {
            e.currentTarget.select();
          }}
          onChange={(e) => {
            setText(e.target.value);
          }}
        />
        <span className="pile-qty-of">of {formatQty(max)}</span>
        <button
          type="button"
          className="btn2"
          onClick={() => {
            setText(formatQty(max));
          }}
        >
          All
        </button>
      </div>
    </>
  );

  // Blockers on each attacker can go up to all free blockers over the attackers picked.
  const eachMax = (count !== null && count >= 1n ? free / count : free).toString();

  return (
    <TableDialog
      title={`Block ${attackerName}`}
      className="pile-quantity-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        {!single &&
          field(
            'block-attackers',
            `How many ${attackerName} to block`,
            countText,
            setCountText,
            countOk,
            attackers,
            true,
          )}
        {field(
          'block-each',
          single ? `How many ${blockerName}` : `${blockerName} on each ${attackerName}`,
          eachText,
          setEachText,
          eachOk,
          eachMax,
          single,
        )}

        <div className="modal-foot">
          <span className="modal-hint" role="status">
            {hint}
          </span>
          <span className="table-dialog-buttons">
            <button type="button" className="btn2" onClick={onCancel}>
              Cancel
            </button>
            <button type="submit" className="btn2 pri" data-space-primary="" disabled={!valid}>
              {valid ? `Block with ${formatQty(total.toString())}` : 'Block'}
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

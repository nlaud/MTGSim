import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { Qty } from '../../generated/Qty';
import { formatQty, parseCount } from '../cardStackUtils';
import { TableDialog } from './TableDialog';

export interface BlockCounts {
  blockers: Qty;
  attackers: Qty;
}

interface BlockAssignDialogProps {
  blockerName: string;
  attackerName: string;
  freeBlockers: Qty;
  attackers: Qty;
  joining?: boolean | undefined;
  onConfirm: (groups: BlockCounts[]) => void;
  onCancel: () => void;
}

interface Row {
  count: string;
  each: string;
}

function CountField({
  id,
  label,
  hiddenLabel = '',
  text,
  setText,
  ok,
  max,
  autofocus,
}: {
  id: string;
  label: string;
  hiddenLabel?: string;
  text: string;
  setText: (t: string) => void;
  ok: boolean;
  max: Qty;
  autofocus: boolean;
}) {
  return (
    <>
      <label className="table-dialog-label" htmlFor={id}>
        {label}
        {hiddenLabel !== '' && <span className="sr-only">{hiddenLabel}</span>}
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
}

export function BlockAssignDialog({
  blockerName,
  attackerName,
  freeBlockers,
  attackers,
  joining = false,
  onConfirm,
  onCancel,
}: BlockAssignDialogProps) {
  const free = BigInt(freeBlockers);
  const pile = BigInt(attackers);
  const fixed = joining || pile <= 1n;
  const min = (a: bigint, b: bigint) => (a < b ? a : b);
  const [rows, setRows] = useState<Row[]>(() =>
    fixed
      ? [
          {
            count: formatQty(attackers),
            each: formatQty((free / pile > 1n ? free / pile : 1n).toString()),
          },
        ]
      : [{ count: formatQty(min(pile, free).toString()), each: '1' }],
  );

  const parsed = rows.map((r) => ({
    count: fixed ? pile : parseCount(r.count),
    each: parseCount(r.each),
  }));
  const countOk = parsed.map(({ count }) => count !== null && count >= 1n && count <= pile);
  const eachOk = parsed.map(({ each }) => each !== null && each >= 1n);
  const countSum = parsed.reduce((sum, { count }) => sum + (count ?? 0n), 0n);
  const total = parsed.reduce((sum, { count, each }) => sum + (count ?? 0n) * (each ?? 0n), 0n);
  const fieldsOk = countOk.every(Boolean) && eachOk.every(Boolean);
  const valid = fieldsOk && countSum <= pile && total <= free;

  const setRow = (i: number, change: Partial<Row>) => {
    setRows((prev) => prev.map((r, j) => (j === i ? { ...r, ...change } : r)));
  };

  let hint = '';
  if (countOk.some((ok) => !ok)) {
    hint = `Enter a whole number of ${attackerName} from 1 to ${formatQty(attackers)}.`;
  } else if (eachOk.some((ok) => !ok)) {
    hint = `Enter a whole number of ${blockerName} of 1 or more.`;
  } else if (countSum > pile) {
    hint = `That blocks ${formatQty(countSum.toString())} ${attackerName}, and ${formatQty(attackers)} can be blocked.`;
  } else if (total > free) {
    hint = `That needs ${formatQty(total.toString())} ${blockerName}, and ${formatQty(freeBlockers)} are free.`;
  } else if (joining && pile > 1n) {
    hint = `Uses ${formatQty(total.toString())} of ${formatQty(freeBlockers)} ${blockerName} on the ${formatQty(attackers)} ${attackerName} already blocked.`;
  } else if (!fixed) {
    hint = `Uses ${formatQty(total.toString())} of ${formatQty(freeBlockers)} ${blockerName} on ${formatQty(countSum.toString())} of ${formatQty(attackers)} ${attackerName}.`;
  }

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (!valid) return;
    onConfirm(
      parsed.map(({ count, each }) => {
        const c = count ?? 1n;
        return { blockers: (c * (each ?? 1n)).toString(), attackers: c.toString() };
      }),
    );
  };

  const freeFor = (i: number) =>
    parsed.reduce(
      (left, { count, each }, j) => (j === i ? left : left - (count ?? 0n) * (each ?? 0n)),
      free,
    );
  const attackersFor = (i: number) =>
    parsed.reduce((left, { count }, j) => (j === i ? left : left - (count ?? 0n)), pile);
  const clampMax = (n: bigint) => (n < 1n ? '1' : n.toString());

  const body = fixed ? (
    <CountField
      id="block-each"
      label={pile > 1n ? `${blockerName} on each ${attackerName}` : `How many ${blockerName}`}
      text={rows[0]?.each ?? ''}
      setText={(each) => {
        setRow(0, { each });
      }}
      ok={eachOk[0] ?? false}
      max={clampMax(free / pile)}
      autofocus
    />
  ) : (
    <>
      <div className="block-presets">
        <button
          type="button"
          className="btn2"
          onClick={() => {
            setRows([{ count: formatQty(min(pile, free).toString()), each: '1' }]);
          }}
        >
          One on each
        </button>
        <button
          type="button"
          className="btn2"
          onClick={() => {
            setRows([{ count: '1', each: formatQty(freeBlockers) }]);
          }}
        >
          All on one
        </button>
      </div>
      {rows.map((row, i) => {
        const suffix = rows.length > 1 ? `, group ${(i + 1).toString()}` : '';
        const count = parsed[i]?.count ?? null;
        const eachMax = count !== null && count >= 1n ? freeFor(i) / count : freeFor(i);
        return (
          <div
            key={i}
            className="block-group"
            role="group"
            aria-label={rows.length > 1 ? `Group ${(i + 1).toString()}` : undefined}
          >
            {rows.length > 1 && (
              <div className="block-group-head">
                <span>Group {i + 1}</span>
                <button
                  type="button"
                  className="block-group-remove"
                  aria-label={`Remove group ${(i + 1).toString()}`}
                  onClick={() => {
                    setRows((prev) => prev.filter((_, j) => j !== i));
                  }}
                >
                  Remove
                </button>
              </div>
            )}
            <CountField
              id={`block-attackers-${i.toString()}`}
              label={`How many ${attackerName} to block`}
              hiddenLabel={suffix}
              text={row.count}
              setText={(text) => {
                setRow(i, { count: text });
              }}
              ok={(countOk[i] ?? false) && countSum <= pile}
              max={clampMax(attackersFor(i))}
              autofocus={i === 0}
            />
            <CountField
              id={`block-each-${i.toString()}`}
              label={`${blockerName} on each ${attackerName}`}
              hiddenLabel={suffix}
              text={row.each}
              setText={(text) => {
                setRow(i, { each: text });
              }}
              ok={(eachOk[i] ?? false) && total <= free}
              max={clampMax(eachMax)}
              autofocus={false}
            />
          </div>
        );
      })}
      <button
        type="button"
        className="btn2 block-group-add"
        disabled={total >= free || countSum >= pile}
        onClick={() => {
          setRows((prev) => [
            ...prev,
            {
              count: '1',
              each: formatQty((free - total > 1n ? free - total : 1n).toString()),
            },
          ]);
        }}
      >
        Add a group
      </button>
    </>
  );

  return (
    <TableDialog
      title={`Block ${attackerName}`}
      className="pile-quantity-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        {body}
        <div className="modal-foot">
          <span className={valid ? 'modal-hint modal-note' : 'modal-hint'} role="status">
            {hint}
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
              {valid ? `Block with ${formatQty(total.toString())}` : 'Block'}
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

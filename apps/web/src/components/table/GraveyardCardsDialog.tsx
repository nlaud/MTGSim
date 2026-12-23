import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import { CardChoice } from './CardChoice';
import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';
import { dredgeLabel, exileLabel, limitHint } from './graveyardCards';

export interface GraveyardCardOption {
  id: number;
  name: string;
  imageUrl?: string | null | undefined;
  qty: number;
  manaValue?: number | undefined;
  dredge?: number | undefined;
}

interface GraveyardCardsDialogProps {
  options: GraveyardCardOption[];
  sourceName?: string | undefined;
  ability?: AskerText | undefined;
  delves?: boolean | undefined;
  max?: number | undefined;
  minCards?: number | undefined;
  minManaValue?: number | undefined;
  onCancel?: (() => void) | undefined;
  onConfirm: (choices: number[]) => void;
}

export function GraveyardCardsDialog({
  options,
  sourceName,
  ability,
  delves = false,
  max,
  minCards = 0,
  minManaValue = 0,
  onCancel,
  onConfirm,
}: GraveyardCardsDialogProps) {
  const rows = options.flatMap((option) =>
    Array.from({ length: Math.max(1, option.qty) }, (_, copy) => ({
      key: `${option.id.toString()}-${copy.toString()}`,
      id: option.id,
      name: option.name,
      imageUrl: option.imageUrl,
      manaValue: option.manaValue ?? 0,
      dredge: option.dredge,
    })),
  );
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const selectedRows = rows.filter((row) => selected.has(row.key));
  const selectedManaValue = selectedRows.reduce((sum, row) => sum + row.manaValue, 0);
  const dredging = rows.some((row) => row.dredge !== undefined);
  const ready = selectedRows.length >= minCards && selectedManaValue >= minManaValue;

  const toggle = (key: string) => {
    const next = new Set(selected);
    if (next.has(key)) next.delete(key);
    else {
      const oldest = next.values().next();
      if (max !== undefined && next.size >= max && !oldest.done) next.delete(oldest.value);
      next.add(key);
    }
    setSelected(next);
  };
  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (!ready) return;
    onConfirm(selectedRows.map((row) => row.id));
  };

  return (
    <TableDialog
      title={
        dredging
          ? 'Dredge a card instead of drawing?'
          : delves
            ? 'Delve: exile cards to pay for the spell'
            : 'Exile cards from your graveyard'
      }
      {...(sourceName === undefined ? {} : { subtitle: sourceName })}
      ability={ability}
      className="card-pick-dialog graveyard-cards-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        <div className="card-choice-grid" role="group" aria-label="Cards in your graveyard">
          {rows.map((row) => (
            <CardChoice
              key={row.key}
              name={row.name}
              imageUrl={row.imageUrl}
              detail={
                row.dredge === undefined ? undefined : (
                  <span className="time-travel-now">Dredge {row.dredge.toString()}</span>
                )
              }
              role="checkbox"
              selected={selected.has(row.key)}
              onClick={() => {
                toggle(row.key);
              }}
            />
          ))}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            {dredging
              ? 'Mill the number of cards to return the card to your hand.'
              : (delves ? 'Each card pays for {1}. ' : '') +
                limitHint(max, minCards, minManaValue, selectedRows.length, selectedManaValue)}
          </span>
          <span className="table-dialog-buttons">
            {onCancel && (
              <button type="button" className="btn2" onClick={onCancel}>
                Cancel
                <kbd>Esc</kbd>
              </button>
            )}
            <button
              type="submit"
              className="btn2 pri"
              disabled={!ready}
              data-space-primary=""
              data-sound="confirm"
            >
              {dredging
                ? dredgeLabel(selectedRows[0]?.dredge)
                : exileLabel(selected.size, minCards > 0 || minManaValue > 0)}
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

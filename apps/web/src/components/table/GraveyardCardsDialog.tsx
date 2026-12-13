import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import { CardChoice } from './CardChoice';
import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';
import { exileLabel, limitHint } from './graveyardCards';

export interface GraveyardCardOption {
  id: number;
  name: string;
  imageUrl?: string | null | undefined;
  qty: number;
}

interface GraveyardCardsDialogProps {
  options: GraveyardCardOption[];
  sourceName?: string | undefined;
  ability?: AskerText | undefined;
  max?: number | undefined;
  onCancel?: (() => void) | undefined;
  onConfirm: (choices: number[]) => void;
}

export function GraveyardCardsDialog({
  options,
  sourceName,
  ability,
  max,
  onCancel,
  onConfirm,
}: GraveyardCardsDialogProps) {
  const rows = options.flatMap((option) =>
    Array.from({ length: Math.max(1, option.qty) }, (_, copy) => ({
      key: `${option.id.toString()}-${copy.toString()}`,
      id: option.id,
      name: option.name,
      imageUrl: option.imageUrl,
    })),
  );
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());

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
    onConfirm(rows.filter((row) => selected.has(row.key)).map((row) => row.id));
  };

  return (
    <TableDialog
      title="Exile cards from your graveyard"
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
            {limitHint(max)}
          </span>
          <span className="table-dialog-buttons">
            {onCancel && (
              <button type="button" className="btn2" onClick={onCancel}>
                Cancel
                <kbd>Esc</kbd>
              </button>
            )}
            <button type="submit" className="btn2 pri" data-space-primary="" data-sound="confirm">
              {exileLabel(selected.size)}
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

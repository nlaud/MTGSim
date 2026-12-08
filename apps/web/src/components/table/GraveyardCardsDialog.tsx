import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import { CardChoice } from './CardChoice';
import { TableDialog } from './TableDialog';
import type { AskerText } from './askerText';
import { exileLabel } from './graveyardCards';

export interface GraveyardCardOption {
  /** The group id of the pile the card is in. */
  id: number;
  name: string;
  imageUrl?: string | null | undefined;
  /** How many of the pile are listed: one row for each card that can be chosen. */
  qty: number;
}

interface GraveyardCardsDialogProps {
  /** The cards of the graveyard that can be exiled. */
  options: GraveyardCardOption[];
  /** The name of the permanent that enters. */
  sourceName?: string | undefined;
  /** The ability that asks, with its rules text. */
  ability?: AskerText | undefined;
  /** Gets the group id of every card chosen, once for each card of a pile. */
  onConfirm: (choices: number[]) => void;
}

/**
 * Asks which cards of a graveyard a permanent exiles as it enters (rule 614.13a). Cards in a
 * graveyard have no tile on the table, so they are listed here. The game waits for the answer,
 * so the dialog has no cancel; choosing none is an answer.
 */
export function GraveyardCardsDialog({
  options,
  sourceName,
  ability,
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
    else next.add(key);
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
    >
      <form onSubmit={submit}>
        <div className="card-choice-grid" role="group" aria-label="Cards in your graveyard">
          {rows.map((row, index) => (
            <CardChoice
              key={row.key}
              name={row.name}
              imageUrl={row.imageUrl}
              role="checkbox"
              selected={selected.has(row.key)}
              autoFocus={index === 0}
              onClick={() => {
                toggle(row.key);
              }}
            />
          ))}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            Choose any number of cards.
          </span>
          <span className="table-dialog-buttons">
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

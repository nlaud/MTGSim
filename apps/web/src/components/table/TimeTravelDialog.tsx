import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { GroupId } from '../../generated/GroupId';
import { CardChoice } from './CardChoice';
import { TableDialog } from './TableDialog';
import { nextTimeChange, timeChangeLabel } from './timeTravelPick';
import type { TimeChange, TimeTravelChoice } from './timeTravelPick';

export interface TimeTravelOption {
  id: GroupId;
  name: string;
  imageUrl?: string | null | undefined;
  copies: number;
  counters: number;
}

interface TimeTravelDialogProps {
  sourceName: string;
  options: readonly TimeTravelOption[];
  onConfirm: (choices: TimeTravelChoice[]) => void;
}

export function TimeTravelDialog({ sourceName, options, onConfirm }: TimeTravelDialogProps) {
  const [changes, setChanges] = useState<ReadonlyMap<string, TimeChange>>(new Map());
  const cards = options.flatMap((option) =>
    Array.from({ length: Math.max(1, option.copies) }, (_, copy) => ({
      ...option,
      key: `${option.id.toString()}-${copy.toString()}`,
    })),
  );

  const cycle = (key: string) => {
    const next = new Map(changes);
    const change = nextTimeChange(next.get(key));
    if (change) next.set(key, change);
    else next.delete(key);
    setChanges(next);
  };
  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    onConfirm(
      cards.flatMap((card): TimeTravelChoice[] => {
        const change = changes.get(card.key);
        return change ? [[card.id, change.add > 0]] : [];
      }),
    );
  };

  return (
    <TableDialog
      title={sourceName ? `Time travel: ${sourceName}` : 'Time travel'}
      subtitle="Click an exiled card to add a time counter. Click it again to remove one."
      className="card-pick-dialog time-travel-dialog"
    >
      <form onSubmit={submit}>
        <div className="card-choice-grid" role="group" aria-label="Exiled cards with time counters">
          {cards.map((card) => {
            const change = changes.get(card.key);
            const label = change ? timeChangeLabel(change, '1') : undefined;
            const now = `${card.counters.toString()} time counter${card.counters === 1 ? '' : 's'}`;
            return (
              <CardChoice
                key={card.key}
                name={card.name}
                imageUrl={card.imageUrl}
                selected={change !== undefined}
                mark={change?.add ? '+1' : '-1'}
                detail={<span className="time-travel-now">{now}</span>}
                label={`${card.name}, ${now}${label ? `, ${label.title}` : ''}`}
                onClick={() => {
                  cycle(card.key);
                }}
              />
            );
          })}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            {changes.size === 0 ? 'No changes.' : `${changes.size.toString()} changing.`}
          </span>
          <span className="table-dialog-buttons">
            <button type="submit" className="btn2 pri" data-space-primary="" data-sound="confirm">
              Confirm
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

import { useState } from 'react';
import type { LibraryPickPurpose } from '../../generated/LibraryPickPurpose';
import { CardFace } from './CardChoice';
import { TableDialog } from './TableDialog';

export interface LibraryPickCard {
  groupId: number;
  cardId: string;
  name: string;
  selectable: boolean;
  imageUrl?: string | null | undefined;
}

interface LibraryPickDialogProps {
  purpose: LibraryPickPurpose;
  cards: readonly LibraryPickCard[];
  min: number;
  max: number;
  description?: string | undefined;
  onAnswer: (chosen: number[]) => void;
}

function destLabel(dest: string): string {
  switch (dest) {
    case 'battlefield':
      return 'onto the battlefield';
    case 'library':
      return 'on top of the library';
    case 'graveyard':
      return 'into the graveyard';
    case 'exile':
      return 'into exile';
    default:
      return 'into your hand';
  }
}

export function LibraryPickDialog({
  purpose,
  cards,
  min,
  max,
  description,
  onAnswer,
}: LibraryPickDialogProps) {
  const [chosen, setChosen] = useState<number[]>([]);
  const [query, setQuery] = useState('');

  const showFilter = cards.length > 7;
  const trimmed = query.trim().toLowerCase();
  const visible = trimmed
    ? cards.filter((card) => card.name.toLowerCase().includes(trimmed))
    : cards;

  const isSearch = purpose.kind === 'search';
  const title = isSearch ? 'Search the library' : 'Look at the top cards';
  const dest = isSearch
    ? destLabel(purpose.dest)
    : purpose.faceDown
      ? 'into exile face down'
      : destLabel(purpose.chosenTo);
  const kindLabel = description && description.length > 0 ? description : 'card';
  const subtitle =
    max === 0
      ? 'No card can be chosen.'
      : min === 0
        ? `Choose up to ${max.toString()} ${kindLabel}${max === 1 ? '' : 's'} to put ${dest}.`
        : `Choose ${min === max ? min.toString() : `${min.toString()} to ${max.toString()}`} ${kindLabel}${max === 1 ? '' : 's'} to put ${dest}.`;

  const toggle = (card: LibraryPickCard) => {
    if (!card.selectable) return;
    setChosen((prev) => {
      if (prev.includes(card.groupId)) {
        return prev.filter((id) => id !== card.groupId);
      }
      if (prev.length >= max) {
        return max === 1 ? [card.groupId] : prev;
      }
      return [...prev, card.groupId];
    });
  };

  const valid = chosen.length >= min && chosen.length <= max;
  const confirmLabel = min === 0 && chosen.length === 0 ? 'Fail to find' : 'Confirm';

  return (
    <TableDialog
      title={title}
      subtitle={subtitle}
      className="card-pick-dialog library-action-dialog"
    >
      {showFilter && (
        <div className="library-filter-bar">
          <input
            type="text"
            className="input library-filter-input"
            placeholder="Filter by card name"
            aria-label="Filter library cards"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
            }}
          />
        </div>
      )}
      <div className="library-card-row" role="group" aria-label="Library cards">
        {visible.map((card) => {
          const selected = chosen.includes(card.groupId);
          return (
            <button
              key={card.groupId}
              type="button"
              className={
                selected
                  ? 'card-choice selected'
                  : card.selectable
                    ? 'card-choice'
                    : 'card-choice disabled'
              }
              aria-pressed={selected}
              disabled={!card.selectable}
              onClick={() => {
                toggle(card);
              }}
            >
              <span className="card-choice-face">
                <CardFace name={card.name} imageUrl={card.imageUrl} />
                {selected && (
                  <span className="pick-badge" aria-hidden="true">
                    ✓
                  </span>
                )}
              </span>
              <span className="card-choice-name">{card.name}</span>
            </button>
          );
        })}
      </div>
      <div className="modal-foot">
        <span className="library-pick-count">
          {chosen.length} / {max} chosen
        </span>
        <span className="table-dialog-buttons">
          <button
            type="button"
            className="btn2 pri"
            disabled={!valid}
            onClick={() => {
              onAnswer(chosen);
            }}
          >
            {confirmLabel}
          </button>
        </span>
      </div>
    </TableDialog>
  );
}

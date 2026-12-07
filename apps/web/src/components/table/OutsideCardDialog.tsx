import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { OutsideCardOption } from '../../generated/OutsideCardOption';
import { formatManaCost } from './manaCost';
import { TableDialog } from './TableDialog';

export interface OutsideCardDialogProps {
  /** The cards of the sideboard that match what the effect asks for. */
  cards: OutsideCardOption[];
  onConfirm: (choiceIndex: number) => void;
}

/**
 * Asks which card to take from outside the game, with the matching cards of the sideboard
 * listed (rule 108.3b).
 */
export function OutsideCardDialog({ cards, onConfirm }: OutsideCardDialogProps) {
  const [selected, setSelected] = useState<number | null>(null);

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (selected !== null) onConfirm(selected);
  };

  return (
    <TableDialog
      title="Choose a card from outside the game"
      subtitle="These cards of your sideboard fit. The one you choose goes into your hand."
      className="outside-card-dialog"
    >
      <form onSubmit={submit}>
        <div className="choice-list" role="radiogroup" aria-label="Sideboard cards">
          {cards.map((card, index) => {
            const isSelected = selected === index;
            return (
              <button
                key={card.cardId}
                type="button"
                className={isSelected ? 'choice-card selected' : 'choice-card'}
                role="radio"
                aria-checked={isSelected}
                data-autofocus={index === 0 ? true : undefined}
                onClick={() => {
                  setSelected(index);
                }}
                onDoubleClick={() => {
                  onConfirm(index);
                }}
              >
                <span className="choice-mark" aria-hidden="true">
                  {isSelected ? '◉' : '○'}
                </span>
                <span className="choice-text">
                  <span className="face-option-name">{card.name}</span>
                  {card.manaCost && (
                    <span className="face-option-cost">{formatManaCost(card.manaCost)}</span>
                  )}
                </span>
              </button>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            {selected === null ? 'Select a card to confirm.' : ''}
          </span>
          <span className="table-dialog-buttons">
            <button
              type="submit"
              className="btn2 pri"
              data-space-primary=""
              data-sound="confirm"
              disabled={selected === null}
            >
              Confirm
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

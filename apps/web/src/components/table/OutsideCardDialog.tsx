import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { OutsideCardOption } from '../../generated/OutsideCardOption';
import type { CardDetail } from '../../generated/CardDetail';
import { CardChoice } from './CardChoice';
import { cardPicture } from './cardPicture';
import { TableDialog } from './TableDialog';

export interface OutsideCardDialogProps {
  /** The cards of the sideboard that match what the effect asks for. */
  cards: OutsideCardOption[];
  cardCache?: Record<string, CardDetail>;
  onConfirm: (choiceIndex: number) => void;
}

/**
 * Asks which card to take from outside the game, with the matching cards of the sideboard
 * listed (rule 108.3b).
 */
export function OutsideCardDialog({ cards, cardCache = {}, onConfirm }: OutsideCardDialogProps) {
  const [selected, setSelected] = useState<number | null>(null);

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (selected !== null) onConfirm(selected);
  };

  return (
    <TableDialog
      title="Choose a card from outside the game"
      subtitle="These cards of your sideboard fit. The one you choose goes into your hand."
      className="card-pick-dialog outside-card-dialog"
    >
      <form onSubmit={submit}>
        <div className="card-choice-grid" role="radiogroup" aria-label="Sideboard cards">
          {cards.map((card, index) => (
            <CardChoice
              key={card.cardId}
              name={card.name}
              imageUrl={cardPicture(card.cardId, cardCache)}
              role="radio"
              selected={selected === index}
              autoFocus={index === 0}
              onClick={() => {
                setSelected(index);
              }}
              onDoubleClick={() => {
                onConfirm(index);
              }}
            />
          ))}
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

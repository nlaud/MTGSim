import { useState } from 'react';
import { TableDialog } from './TableDialog';

export interface LibraryOrderCard {
  /** The group id of the card in the library. */
  id: number;
  name: string;
}

interface LibraryOrderDialogProps {
  /** The cards that were put into the library together, in the order they have now. */
  cards: readonly LibraryOrderCard[];
  onAnswer: (order: number[]) => void;
}

/**
 * Asks the owner of cards that were put into a library at the same time to arrange them
 * (rule 401.4). The player clicks the cards in the order they want them, top card first, as
 * when ordering cards on Arena. The other players never see the order.
 */
export function LibraryOrderDialog({ cards, onAnswer }: LibraryOrderDialogProps) {
  const [picked, setPicked] = useState<number[]>([]);
  const done = picked.length === cards.length;

  const toggle = (id: number) => {
    setPicked((current) =>
      current.includes(id) ? current.filter((other) => other !== id) : [...current, id],
    );
  };

  return (
    <TableDialog
      title="Arrange the cards"
      subtitle="Click the cards in the order they go into the library, the top card first."
      className="library-order-dialog"
    >
      <div className="choice-list" role="group" aria-label="Cards to arrange">
        {cards.map((card, index) => {
          const place = picked.indexOf(card.id);
          return (
            <button
              key={card.id}
              type="button"
              className={place >= 0 ? 'choice-card selected' : 'choice-card'}
              aria-pressed={place >= 0}
              data-autofocus={index === 0 ? '' : undefined}
              onClick={() => {
                toggle(card.id);
              }}
            >
              <span className="choice-mark" aria-hidden="true">
                {place >= 0 ? String(place + 1) : '○'}
              </span>
              <span className="choice-text">{card.name}</span>
            </button>
          );
        })}
      </div>
      <div className="modal-foot">
        <span className="table-dialog-buttons">
          <button
            type="button"
            className="btn2"
            disabled={picked.length === 0}
            onClick={() => {
              setPicked([]);
            }}
          >
            Start over
          </button>
          <button
            type="button"
            className="btn2 pri"
            disabled={!done}
            onClick={() => {
              onAnswer(picked);
            }}
          >
            Confirm order
          </button>
        </span>
      </div>
    </TableDialog>
  );
}

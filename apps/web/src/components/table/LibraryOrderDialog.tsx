import { useState } from 'react';
import { CardChoice } from './CardChoice';
import { TableDialog } from './TableDialog';

export interface LibraryOrderCard {
  /** The group id of the card in the library. */
  id: number;
  name: string;
  imageUrl?: string | null | undefined;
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
      className="card-pick-dialog library-order-dialog"
    >
      <div className="card-choice-grid" role="group" aria-label="Cards to arrange">
        {cards.map((card, index) => {
          const place = picked.indexOf(card.id);
          return (
            <CardChoice
              key={card.id}
              name={card.name}
              imageUrl={card.imageUrl}
              selected={place >= 0}
              mark={(place + 1).toString()}
              autoFocus={index === 0}
              onClick={() => {
                toggle(card.id);
              }}
            />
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

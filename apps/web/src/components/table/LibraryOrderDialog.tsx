import { useState } from 'react';
import { CardChoice } from './CardChoice';
import { TableDialog } from './TableDialog';

export interface LibraryOrderCard {
  id: number;
  name: string;
  imageUrl?: string | null | undefined;
}

interface LibraryOrderDialogProps {
  cards: readonly LibraryOrderCard[];
  onAnswer: (order: number[]) => void;
}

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
        {cards.map((card) => {
          const place = picked.indexOf(card.id);
          return (
            <CardChoice
              key={card.id}
              name={card.name}
              imageUrl={card.imageUrl}
              selected={place >= 0}
              mark={(place + 1).toString()}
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

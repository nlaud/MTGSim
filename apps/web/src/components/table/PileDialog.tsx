import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import { formatCardText } from './abilitySummary';
import { firstPileIndices, partitionPileCards, togglePileCard } from './piles';
import { TableDialog } from './TableDialog';

interface SeparatePilesDialogProps {
  /** The revealed card names to split into two piles (rule 700.3). */
  cards: string[];
  onConfirm: (firstPile: number[]) => void;
}

/**
 * Lets a player separate revealed cards into two piles by clicking cards to move them between
 * Pile 1 and Pile 2 (rule 700.3a). Either pile may be empty (rule 700.3d).
 */
export function SeparatePilesDialog({ cards, onConfirm }: SeparatePilesDialogProps) {
  const [firstPile, setFirstPile] = useState<Set<number>>(() => new Set(cards.map((_, i) => i)));
  const { pile1, pile2 } = partitionPileCards(cards, firstPile);

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    onConfirm(firstPileIndices(firstPile));
  };

  return (
    <TableDialog
      title="Separate into two piles"
      subtitle="Click a card to move it between Pile 1 and Pile 2."
      className="pile-dialog"
    >
      <form onSubmit={submit}>
        <div className="pile-columns">
          {[
            { label: 'Pile 1', target: 'Pile 2', entries: pile1 },
            { label: 'Pile 2', target: 'Pile 1', entries: pile2 },
          ].map(({ label, target, entries }) => (
            <div
              key={label}
              className="pile-column"
              role="group"
              aria-label={`${label} (${entries.length.toString()})`}
            >
              <div className="pile-column-head">
                <span>{label}</span>
                <span className="pile-count">{entries.length}</span>
              </div>
              <div className="pile-card-list">
                {entries.length === 0 ? (
                  <p className="pile-empty">Empty pile</p>
                ) : (
                  entries.map(({ index, name }) => {
                    const display = formatCardText(name);
                    return (
                      <button
                        key={index}
                        type="button"
                        className="choice-card pile-card-btn"
                        aria-label={`Move ${display} to ${target}`}
                        onClick={() => {
                          setFirstPile((prev) => togglePileCard(prev, index));
                        }}
                      >
                        <span className="choice-text">{display}</span>
                      </button>
                    );
                  })
                )}
              </div>
            </div>
          ))}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            Pile 1: {pile1.length}, Pile 2: {pile2.length}
          </span>
          <span className="table-dialog-buttons">
            <button type="submit" className="btn2 pri" data-space-primary="" data-sound="confirm">
              Confirm piles
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}

interface ChoosePileDialogProps {
  /** The two piles of revealed card names (rule 700.3). */
  piles: string[][];
  onChoose: (pile: number) => void;
}

/**
 * Lets a player pick one of two revealed piles by clicking it (rule 700.3).
 */
export function ChoosePileDialog({ piles, onChoose }: ChoosePileDialogProps) {
  return (
    <TableDialog
      title="Choose a pile"
      subtitle="Click a pile to put its cards into your hand."
      className="pile-dialog"
    >
      <div className="pile-columns" role="group" aria-label="Piles">
        {piles.map((cards, index) => {
          const label = `Pile ${(index + 1).toString()}`;
          return (
            <button
              key={index}
              type="button"
              className="choice-card pile-pick-card"
              aria-label={`Choose ${label}`}
              data-autofocus={index === 0 ? true : undefined}
              onClick={() => {
                onChoose(index);
              }}
            >
              <span className="pile-column-head">
                <span>{label}</span>
                <span className="pile-count">{cards.length}</span>
              </span>
              {cards.length === 0 ? (
                <span className="pile-empty">Empty pile</span>
              ) : (
                <ul className="pile-pick-list">
                  {cards.map((name, cardIdx) => (
                    <li key={cardIdx}>{formatCardText(name)}</li>
                  ))}
                </ul>
              )}
            </button>
          );
        })}
      </div>
    </TableDialog>
  );
}

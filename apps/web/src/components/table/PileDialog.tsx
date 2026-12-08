import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { CardDetail } from '../../generated/CardDetail';
import type { PileCard } from '../../generated/PileCard';
import type { PilePurpose } from '../../generated/PilePurpose';
import { CardChoice, CardFace } from './CardChoice';
import { cardPicture } from './cardPicture';
import { firstPileIndices, partitionPileCards, togglePileCard } from './piles';
import { TableDialog } from './TableDialog';

interface SeparatePilesDialogProps {
  /** The revealed cards to split into two piles (rule 700.3). */
  cards: PileCard[];
  cardCache?: Record<string, CardDetail>;
  onConfirm: (firstPile: number[]) => void;
}

/**
 * Lets a player separate revealed cards into two piles by clicking cards to move them between
 * Pile 1 and Pile 2 (rule 700.3a). Either pile may be empty (rule 700.3d).
 */
export function SeparatePilesDialog({
  cards,
  cardCache = {},
  onConfirm,
}: SeparatePilesDialogProps) {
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
                  entries.map(({ index, card }) => (
                    <CardChoice
                      key={index}
                      name={card.name}
                      imageUrl={cardPicture(card.cardId, cardCache)}
                      label={`Move ${card.name} to ${target}`}
                      onClick={() => {
                        setFirstPile((prev) => togglePileCard(prev, index));
                      }}
                    />
                  ))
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
  piles: PileCard[][];
  cardCache?: Record<string, CardDetail>;
  /** What happens to the chosen pile. */
  purpose?: PilePurpose;
  onChoose: (pile: number) => void;
}

const PILE_TEXT: Record<PilePurpose, { title: string; subtitle: string }> = {
  hand: {
    title: 'Choose a pile',
    subtitle: 'Click a pile. Its cards go to the hand and the other pile goes to the graveyard.',
  },
  manifest: {
    title: 'Choose a card to manifest',
    subtitle:
      'Click the card to put onto the battlefield face down. The other goes to your graveyard.',
  },
  exileToGraveyard: {
    title: 'Choose a card in exile',
    subtitle:
      "Click a card to put it into its owner's graveyard. A face-down pile gives one of its cards at random.",
  },
};

/** Whether it is a card in exile that the player who picks may not look at (rule 406.4). */
function isHidden(card: PileCard | undefined, purpose: PilePurpose): boolean {
  return purpose === 'exileToGraveyard' && card?.cardId === null;
}

/** What each pile is called. Face-down piles look alike, so they get numbers. */
function pileLabels(piles: PileCard[][], purpose: PilePurpose): string[] {
  if (purpose === 'hand') return piles.map((_, index) => `Pile ${(index + 1).toString()}`);
  let hidden = 0;
  return piles.map((cards) => {
    if (!isHidden(cards[0], purpose)) return cards[0]?.name ?? 'Card';
    hidden += 1;
    return `Face-down pile ${hidden.toString()}`;
  });
}

/**
 * Lets a player pick one of the piles by clicking it: revealed cards (rule 700.3) or the cards
 * and face-down piles in exile (rule 406.4).
 */
export function ChoosePileDialog({
  piles,
  cardCache = {},
  purpose = 'hand',
  onChoose,
}: ChoosePileDialogProps) {
  const labels = pileLabels(piles, purpose);
  return (
    <TableDialog
      title={PILE_TEXT[purpose].title}
      subtitle={PILE_TEXT[purpose].subtitle}
      className="pile-dialog"
    >
      <div className="pile-columns" role="group" aria-label="Piles">
        {piles.map((cards, index) => {
          const label = labels[index] ?? 'Pile';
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
                {(purpose === 'hand' || isHidden(cards[0], purpose)) && (
                  <span className="pile-count">{cards.length}</span>
                )}
              </span>
              {cards.length === 0 ? (
                <span className="pile-empty">Empty pile</span>
              ) : (
                <span className="pile-card-list">
                  {cards.map((card, cardIdx) => (
                    <span key={cardIdx} className="card-choice-face" title={card.name}>
                      {isHidden(card, purpose) ? (
                        <span className="card-choice-back" />
                      ) : (
                        <CardFace name={card.name} imageUrl={cardPicture(card.cardId, cardCache)} />
                      )}
                    </span>
                  ))}
                </span>
              )}
            </button>
          );
        })}
      </div>
    </TableDialog>
  );
}

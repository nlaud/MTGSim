import { useState } from 'react';
import type { LibraryArrangeKind } from '../../generated/LibraryArrangeKind';
import { CardFace } from './CardChoice';
import { TableDialog } from './TableDialog';

export interface LibraryArrangeCard {
  groupId: number;
  cardId: string;
  name: string;
  imageUrl?: string | null | undefined;
}

interface LibraryArrangeDialogProps {
  kind: LibraryArrangeKind;
  cards: readonly LibraryArrangeCard[];
  ownerName?: string | undefined;
  onAnswer: (top: number[], other: number[]) => void;
}

function dialogTitle(kind: LibraryArrangeKind, count: number): string {
  switch (kind) {
    case 'scry':
      return `Scry ${count.toString()}`;
    case 'surveil':
      return `Surveil ${count.toString()}`;
    case 'fateseal':
      return `Fateseal ${count.toString()}`;
    case 'reorder':
      return 'Put cards back in any order';
    case 'reorderBottom':
      return 'Order cards on the bottom';
    case 'explore':
      return 'Explore';
    case 'clash':
      return 'Clash';
  }
}

function dialogSubtitle(kind: LibraryArrangeKind, ownerName?: string): string {
  const who = ownerName ? `${ownerName}'s` : 'your';
  switch (kind) {
    case 'scry':
      return 'Put any number on the bottom of your library and the rest on top.';
    case 'surveil':
      return 'Put any number into your graveyard and the rest on top of your library.';
    case 'fateseal':
      return `Put any number on the bottom of ${who} library and the rest on top.`;
    case 'reorder':
      return 'Put the cards back on top of your library in order, top card first.';
    case 'reorderBottom':
      return 'Choose the order the cards go on the bottom of your library.';
    case 'explore':
      return 'This card was revealed. Leave it on top of your library or put it into your graveyard.';
    case 'clash':
      return 'You revealed this card. Leave it on top of your library or put it on the bottom.';
  }
}

function otherLabel(kind: LibraryArrangeKind): string {
  return kind === 'surveil' || kind === 'explore' ? 'Graveyard' : 'Bottom';
}

export function LibraryArrangeDialog({
  kind,
  cards,
  ownerName,
  onAnswer,
}: LibraryArrangeDialogProps) {
  const canSplit = kind !== 'reorder' && kind !== 'reorderBottom';
  const [top, setTop] = useState<number[]>(() => cards.map((card) => card.groupId));
  const [other, setOther] = useState<number[]>([]);

  const moveToTop = (id: number) => {
    setOther((prev) => prev.filter((item) => item !== id));
    setTop((prev) => (prev.includes(id) ? prev : [...prev, id]));
  };

  const moveToOther = (id: number) => {
    if (!canSplit) return;
    setTop((prev) => prev.filter((item) => item !== id));
    setOther((prev) => (prev.includes(id) ? prev : [...prev, id]));
  };

  const moveAllToTop = () => {
    setTop(cards.map((card) => card.groupId));
    setOther([]);
  };

  const moveAllToOther = () => {
    if (!canSplit) return;
    setTop([]);
    setOther(cards.map((card) => card.groupId));
  };

  const otherName = otherLabel(kind);

  return (
    <TableDialog
      title={dialogTitle(kind, cards.length)}
      subtitle={dialogSubtitle(kind, ownerName)}
      className="card-pick-dialog library-action-dialog"
    >
      <div className="library-card-row" role="group" aria-label="Library cards to arrange">
        {cards.map((card) => {
          const topIdx = top.indexOf(card.groupId);
          const otherIdx = other.indexOf(card.groupId);
          const inTop = topIdx >= 0;
          const placeLabel = inTop
            ? top.length > 1
              ? `Top ${(topIdx + 1).toString()}`
              : 'Top'
            : other.length > 1
              ? `${otherName} ${(otherIdx + 1).toString()}`
              : otherName;
          return (
            <div
              key={card.groupId}
              className={inTop ? 'library-card-slot on-top' : 'library-card-slot on-other'}
            >
              <div className="card-choice-face">
                <CardFace name={card.name} imageUrl={card.imageUrl} />
                <span className="library-place-badge">{placeLabel}</span>
              </div>
              <span className="card-choice-name">{card.name}</span>
              {canSplit && (
                <div className="library-slot-actions">
                  <button
                    type="button"
                    className={inTop ? 'btn2 pri library-dest-btn' : 'btn2 library-dest-btn'}
                    aria-pressed={inTop}
                    aria-label={`Put ${card.name} on top`}
                    onClick={() => {
                      moveToTop(card.groupId);
                    }}
                  >
                    Top
                  </button>
                  <button
                    type="button"
                    className={!inTop ? 'btn2 pri library-dest-btn' : 'btn2 library-dest-btn'}
                    aria-pressed={!inTop}
                    aria-label={`Put ${card.name} on ${otherName.toLowerCase()}`}
                    onClick={() => {
                      moveToOther(card.groupId);
                    }}
                  >
                    {otherName}
                  </button>
                </div>
              )}
            </div>
          );
        })}
      </div>
      <div className="modal-foot">
        {canSplit && cards.length > 1 && (
          <span className="table-dialog-buttons">
            <button type="button" className="btn2" onClick={moveAllToTop}>
              All top
            </button>
            <button type="button" className="btn2" onClick={moveAllToOther}>
              All {otherName.toLowerCase()}
            </button>
          </span>
        )}
        <span className="table-dialog-buttons">
          <button
            type="button"
            className="btn2 pri"
            onClick={() => {
              onAnswer(top, other);
            }}
          >
            Confirm
          </button>
        </span>
      </div>
    </TableDialog>
  );
}

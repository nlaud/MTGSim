import { useState } from 'react';
import type { LibraryArrangeKind } from '../../generated/LibraryArrangeKind';
import { CardFace } from './CardChoice';
import { TableDialog } from './TableDialog';
import { useHandDrag } from './useHandDrag';

type ArrangeKind = LibraryArrangeKind | 'place';

export interface LibraryArrangeCard {
  groupId: number;
  cardId: string;
  name: string;
  imageUrl?: string | null | undefined;
}

interface LibraryArrangeDialogProps {
  kind: ArrangeKind;
  cards: readonly LibraryArrangeCard[];
  ownerName?: string | undefined;
  onAnswer: (top: number[], other: number[]) => void;
}

function dialogTitle(kind: ArrangeKind, count: number): string {
  switch (kind) {
    case 'scry':
      return `Scry ${count.toString()}`;
    case 'surveil':
      return `Surveil ${count.toString()}`;
    case 'fateseal':
      return `Fateseal ${count.toString()}`;
    case 'reorder':
      return 'Put cards back in any order';
    case 'place':
      return 'Arrange the cards';
    case 'reorderBottom':
      return 'Order cards on the bottom';
    case 'explore':
      return 'Explore';
    case 'clash':
      return 'Clash';
  }
}

function dialogSubtitle(kind: ArrangeKind, ownerName?: string): string {
  const who = ownerName ? `${ownerName}'s` : 'your';
  switch (kind) {
    case 'scry':
      return 'Put any number on the bottom of your library and the rest on top.';
    case 'surveil':
      return 'Put any number into your graveyard and the rest on top of your library.';
    case 'fateseal':
      return `Put any number on the bottom of ${who} library and the rest on top.`;
    case 'reorder':
      return 'Choose the order the cards go back on top of your library.';
    case 'reorderBottom':
      return 'Choose the order the cards go on the bottom of your library.';
    case 'place':
      return 'Choose the order the cards go into the library.';
    case 'explore':
      return 'This card was revealed. Leave it on top of your library or put it into your graveyard.';
    case 'clash':
      return 'You revealed this card. Leave it on top of your library or put it on the bottom.';
  }
}

function otherLabel(kind: ArrangeKind): string {
  return kind === 'surveil' || kind === 'explore' ? 'Graveyard' : 'Bottom';
}

const DIVIDER = 'divider';

const keyOf = (id: number) => id.toString();

function placeLabel(name: string, place: number, count: number): string {
  return count > 1 ? `${name} ${(place + 1).toString()}` : name;
}

export function LibraryArrangeDialog({
  kind,
  cards,
  ownerName,
  onAnswer,
}: LibraryArrangeDialogProps) {
  const canSplit = kind !== 'reorder' && kind !== 'reorderBottom' && kind !== 'place';
  const allKeys = cards.map((card) => keyOf(card.groupId));
  const [order, setOrder] = useState<string[]>(() =>
    canSplit ? [...allKeys, DIVIDER] : [...allKeys],
  );
  const { shown, draggingKey, cardProps } = useHandDrag({ order, onReorder: setOrder });

  const keys = shown ?? order;
  const dividerAt = canSplit ? keys.indexOf(DIVIDER) : keys.length;
  const top = keys.slice(0, dividerAt);
  const other = keys.slice(dividerAt + 1);
  const canOrder = cards.length > 1;
  const firstName = kind === 'reorderBottom' ? 'Bottom' : 'Top';
  const otherName = otherLabel(kind);

  const put = (key: string, onTop: boolean) => {
    if (top.includes(key) === onTop) return;
    const others = order.filter((entry) => entry !== key);
    const at = onTop ? others.indexOf(DIVIDER) : others.length;
    setOrder([...others.slice(0, at), key, ...others.slice(at)]);
  };

  const renderCard = (key: string) => {
    const card = cards.find((candidate) => keyOf(candidate.groupId) === key);
    if (!card) return null;
    const inTop = top.includes(key);
    const place = inTop
      ? placeLabel(firstName, top.indexOf(key), top.length)
      : placeLabel(otherName, other.indexOf(key), other.length);
    return (
      <div
        key={key}
        className={[
          'library-card-slot',
          inTop ? 'on-top' : 'on-other',
          canOrder || canSplit ? 'movable' : '',
          draggingKey === key ? 'dragging' : '',
        ].join(' ')}
        role="group"
        aria-label={`${card.name}, ${place}`}
        tabIndex={0}
        {...cardProps(key)}
      >
        <div className="card-choice-face">
          <CardFace name={card.name} imageUrl={card.imageUrl} />
          <span className="library-place-badge">{place}</span>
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
                put(key, true);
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
                put(key, false);
              }}
            >
              {otherName}
            </button>
          </div>
        )}
      </div>
    );
  };

  const dropPlace = (name: string) => (
    <div className="library-drop-place" aria-hidden="true">
      {name}
    </div>
  );

  return (
    <TableDialog
      title={dialogTitle(kind, cards.length)}
      subtitle={dialogSubtitle(kind, ownerName)}
      className="card-pick-dialog library-action-dialog"
    >
      <div className="library-card-row" role="group" aria-label="Library cards to arrange">
        {canSplit && top.length === 0 && dropPlace('Top')}
        {keys.map((key) =>
          key === DIVIDER ? (
            <div
              key={DIVIDER}
              ref={cardProps(DIVIDER).ref}
              className="library-divider"
              aria-hidden="true"
            />
          ) : (
            renderCard(key)
          ),
        )}
        {canSplit && other.length === 0 && dropPlace(otherName)}
      </div>
      <p className="modal-hint modal-note library-order-hint">
        {canOrder
          ? 'Drag a card to move it, or select it and press Alt + ← or →. The leftmost card is the highest in the library.'
          : 'Drag the card to move it, or select it and press Alt + ← or →.'}
      </p>
      <div className="modal-foot">
        {canSplit && canOrder && (
          <span className="table-dialog-buttons">
            <button
              type="button"
              className="btn2"
              onClick={() => {
                setOrder([...allKeys, DIVIDER]);
              }}
            >
              All top
            </button>
            <button
              type="button"
              className="btn2"
              onClick={() => {
                setOrder([DIVIDER, ...allKeys]);
              }}
            >
              All {otherName.toLowerCase()}
            </button>
          </span>
        )}
        <span className="table-dialog-buttons">
          <button
            type="button"
            className="btn2 pri"
            onClick={() => {
              onAnswer(top.map(Number), other.map(Number));
            }}
          >
            Confirm
          </button>
        </span>
      </div>
    </TableDialog>
  );
}

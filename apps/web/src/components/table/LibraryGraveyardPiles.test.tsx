import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import { LibraryGraveyardPiles } from './LibraryGraveyardPiles';

const top = {
  id: 9,
  qty: '1',
  pinned: false,
  state: {
    kind: { kind: 'card', value: 'card-1' },
    effectiveKeywords: [],
    effectiveTypes: ['creature'],
    effectiveSubtypes: [],
    markedDamage: '0',
    counters: {},
    faceDown: false,
  },
} as unknown as GroupView;

const faceUpExiled = {
  id: 11,
  qty: '1',
  pinned: false,
  state: {
    kind: { kind: 'card', value: 'card-1' },
    owner: 0,
    faceDown: false,
    counters: {},
  },
} as unknown as GroupView;

const hiddenExiled = {
  id: 12,
  qty: '1',
  pinned: false,
  state: {
    kind: null,
    owner: 0,
    faceDown: true,
    counters: {},
  },
} as unknown as GroupView;

const visibleFaceDownExiled = {
  id: 13,
  qty: '1',
  pinned: false,
  state: {
    kind: { kind: 'card', value: 'card-1' },
    owner: 0,
    faceDown: true,
    counters: {},
  },
} as unknown as GroupView;

const cardCache: Record<string, CardDetail> = {
  'card-1': {
    oracleId: 'card-1',
    name: 'Revealed Bear',
    layout: 'normal',
    manaCost: '{1}{G}',
    cmc: 2,
    typeLine: 'Creature - Bear',
    oracleText: '',
    colors: ['G'],
    colorIdentity: ['G'],
    keywords: [],
    legalities: {},
    power: '2',
    toughness: '2',
    loyalty: null,
    defense: null,
    defaultPrintingId: 'p1',
    faces: [],
    rulings: [],
  },
};

describe('LibraryGraveyardPiles', () => {
  it('shows the card back for a library with nothing revealed', () => {
    const { container } = render(
      <LibraryGraveyardPiles seatName="Seat 1" libraryCount="5" graveyard={[]} cardCache={{}} />,
    );
    expect(container.querySelector('.revealed-top')).toBeNull();
    expect(container.querySelector('.library-zone .back')).not.toBeNull();
  });

  it('shows the revealed top card of the library face up', () => {
    const { container } = render(
      <LibraryGraveyardPiles
        seatName="Seat 1"
        libraryCount="5"
        libraryTop={top}
        graveyard={[]}
        cardCache={cardCache}
      />,
    );
    expect(container.querySelector('.library-zone .back')).toBeNull();
    expect(screen.getByLabelText(/Top of Seat 1's library, revealed: Revealed Bear/)).toBeTruthy();
  });

  it('shows an empty exile slot when no cards are exiled', () => {
    const { container } = render(
      <LibraryGraveyardPiles
        seatName="Seat 1"
        libraryCount="5"
        graveyard={[]}
        exile={[]}
        cardCache={cardCache}
      />,
    );
    expect(container.querySelector('.exile-zone .empty-slot')).not.toBeNull();
    expect(container.querySelector('.exile-zone')).toHaveTextContent('Exile 0');
  });

  it('opens a face-up exile pile and closes the graveyard list when switching piles', () => {
    render(
      <LibraryGraveyardPiles
        seatName="Seat 1"
        libraryCount="5"
        graveyard={[top]}
        exile={[faceUpExiled]}
        cardCache={cardCache}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: /Seat 1's graveyard/ }));
    expect(screen.getByRole('dialog', { name: /Seat 1's graveyard list/ })).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: /Seat 1's exile/ }));
    expect(screen.queryByRole('dialog', { name: /Seat 1's graveyard list/ })).toBeNull();
    const dialog = screen.getByRole('dialog', { name: /Seat 1's exile list/ });
    expect(dialog).toBeVisible();
    expect(dialog).toHaveTextContent('Revealed Bear');
    fireEvent.click(screen.getByRole('button', { name: 'Close exile list' }));
    expect(screen.queryByRole('dialog', { name: /Seat 1's exile list/ })).toBeNull();
  });

  it('shows a face-down exiled card as a card back with no name or zoom when hidden', () => {
    const onHoverCard = vi.fn();
    const { container } = render(
      <LibraryGraveyardPiles
        seatName="Seat 1"
        libraryCount="5"
        graveyard={[]}
        exile={[hiddenExiled]}
        cardCache={cardCache}
        onHoverCard={onHoverCard}
      />,
    );
    expect(container.querySelector('.exile-zone .back')).not.toBeNull();
    const pile = screen.getByRole('button', { name: /Top card is face down/ });
    fireEvent.mouseEnter(pile);
    expect(onHoverCard).not.toHaveBeenCalled();
    fireEvent.click(pile);
    const dialog = screen.getByRole('dialog', { name: /Seat 1's exile list/ });
    expect(dialog).toHaveTextContent('Face-down card');
    expect(dialog).not.toHaveTextContent('Revealed Bear');
  });

  it('shows a face-down exiled card face up to a viewer allowed to see it', () => {
    const { container } = render(
      <LibraryGraveyardPiles
        seatName="Seat 1"
        libraryCount="5"
        graveyard={[]}
        exile={[visibleFaceDownExiled]}
        cardCache={cardCache}
      />,
    );
    expect(container.querySelector('.exile-zone .back')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /Seat 1's exile/ }));
    const dialog = screen.getByRole('dialog', { name: /Seat 1's exile list/ });
    expect(dialog).toHaveTextContent('Revealed Bear (top, face down)');
  });

  it('shuffles the cards of the library when it was shuffled since the pile appeared', () => {
    const pile = (libraryShuffles: number) => (
      <LibraryGraveyardPiles
        seatName="Seat 1"
        libraryCount="5"
        libraryShuffles={libraryShuffles}
        graveyard={[]}
        cardCache={cardCache}
      />
    );
    const { container, rerender } = render(pile(2));
    expect(container.querySelector('.shuffled-cards')).toBeNull();
    rerender(pile(3));
    expect(container.querySelector('.shuffled-cards')).not.toBeNull();
  });
});

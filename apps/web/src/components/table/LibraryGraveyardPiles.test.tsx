import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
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
});

import { describe, expect, it } from 'vitest';
import { outsideHandCards } from './outsideHand';
import { makeGroupView } from './testGroups';

describe('outsideHandCards', () => {
  it('finds each card in its zone, in the order the engine lists them', () => {
    const flashback = makeGroupView(4);
    const adventurer = makeGroupView(9);
    const other = makeGroupView(5);
    const cards = outsideHandCards([9, 4], [other, flashback], [adventurer], []);
    expect(cards).toEqual([
      { group: adventurer, zone: 'exile' },
      { group: flashback, zone: 'graveyard' },
    ]);
  });

  it('finds cards in the command zone and companions outside the game', () => {
    const commander = makeGroupView(10);
    const companion = makeGroupView(11);
    const cards = outsideHandCards([11, 10], [], [], [commander], [companion]);
    expect(cards).toEqual([
      { group: companion, zone: 'companion' },
      { group: commander, zone: 'command' },
    ]);
  });

  it('adds the suspended cards after the cards the player can use', () => {
    const adventurer = makeGroupView(9);
    const suspended = makeGroupView(12);
    expect(outsideHandCards([9], [], [suspended, adventurer], [], [], [12])).toEqual([
      { group: adventurer, zone: 'exile' },
      { group: suspended, zone: 'exile', suspended: true },
    ]);
  });

  it('shows one card of the pile on top of the library', () => {
    const top = makeGroupView(14, { qty: '3' });
    expect(outsideHandCards([14], [], [], [], [], [], top)).toEqual([
      { group: { ...top, qty: '1' }, zone: 'library' },
    ]);
  });

  it('leaves out an id that names no group in those zones', () => {
    expect(outsideHandCards([7], [makeGroupView(1)], [], [])).toEqual([]);
  });
});

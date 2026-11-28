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

  it('leaves out an id that names no group in those zones', () => {
    expect(outsideHandCards([7], [makeGroupView(1)], [], [])).toEqual([]);
  });
});

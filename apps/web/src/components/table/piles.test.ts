import { describe, expect, it } from 'vitest';
import { firstPileIndices, partitionPileCards, togglePileCard } from './piles';

describe('pile helpers', () => {
  it('moves cards back and forth between Pile 1 and Pile 2', () => {
    let first = new Set([0, 1, 2]);
    first = togglePileCard(first, 1);
    expect(firstPileIndices(first)).toEqual([0, 2]);
    first = togglePileCard(first, 1);
    expect(firstPileIndices(first)).toEqual([0, 1, 2]);
  });

  it('keeps duplicate card names distinct by position', () => {
    const cards = ['Test Bear', 'Test Cub', 'Test Bear'];
    const first = new Set([2, 0]);
    expect(firstPileIndices(first)).toEqual([0, 2]);
    expect(partitionPileCards(cards, first)).toEqual({
      pile1: [
        { index: 0, name: 'Test Bear' },
        { index: 2, name: 'Test Bear' },
      ],
      pile2: [{ index: 1, name: 'Test Cub' }],
    });
  });

  it('allows an empty pile', () => {
    const cards = ['Test Bear', 'Test Cub'];
    expect(partitionPileCards(cards, new Set())).toEqual({
      pile1: [],
      pile2: [
        { index: 0, name: 'Test Bear' },
        { index: 1, name: 'Test Cub' },
      ],
    });
  });
});

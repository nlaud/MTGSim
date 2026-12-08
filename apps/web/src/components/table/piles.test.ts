import { describe, expect, it } from 'vitest';
import type { PileCard } from '../../generated/PileCard';
import { firstPileIndices, partitionPileCards, togglePileCard } from './piles';

const bear: PileCard = { name: 'Test Bear', cardId: 'bear' };
const cub: PileCard = { name: 'Test Cub', cardId: 'cub' };

describe('pile helpers', () => {
  it('moves cards back and forth between Pile 1 and Pile 2', () => {
    let first = new Set([0, 1, 2]);
    first = togglePileCard(first, 1);
    expect(firstPileIndices(first)).toEqual([0, 2]);
    first = togglePileCard(first, 1);
    expect(firstPileIndices(first)).toEqual([0, 1, 2]);
  });

  it('keeps duplicate card names distinct by position', () => {
    const cards = [bear, cub, bear];
    const first = new Set([2, 0]);
    expect(firstPileIndices(first)).toEqual([0, 2]);
    expect(partitionPileCards(cards, first)).toEqual({
      pile1: [
        { index: 0, card: bear },
        { index: 2, card: bear },
      ],
      pile2: [{ index: 1, card: cub }],
    });
  });

  it('allows an empty pile', () => {
    const cards = [bear, cub];
    expect(partitionPileCards(cards, new Set())).toEqual({
      pile1: [],
      pile2: [
        { index: 0, card: bear },
        { index: 1, card: cub },
      ],
    });
  });
});

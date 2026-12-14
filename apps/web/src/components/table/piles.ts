import type { PileCard } from '../../generated/PileCard';

export function togglePileCard(firstPile: ReadonlySet<number>, index: number): Set<number> {
  const next = new Set(firstPile);
  if (next.has(index)) {
    next.delete(index);
  } else {
    next.add(index);
  }
  return next;
}

export function firstPileIndices(firstPile: ReadonlySet<number>): number[] {
  return [...firstPile].sort((a, b) => a - b);
}

export interface PileCardEntry {
  index: number;
  card: PileCard;
}

export function partitionPileCards(
  cards: readonly PileCard[],
  firstPile: ReadonlySet<number>,
): { pile1: PileCardEntry[]; pile2: PileCardEntry[] } {
  const pile1: PileCardEntry[] = [];
  const pile2: PileCardEntry[] = [];
  for (let index = 0; index < cards.length; index++) {
    const card = cards[index];
    if (card === undefined) continue;
    const entry = { index, card };
    if (firstPile.has(index)) {
      pile1.push(entry);
    } else {
      pile2.push(entry);
    }
  }
  return { pile1, pile2 };
}

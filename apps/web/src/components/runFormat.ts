/** Number and label formats of the run pages. */

export function formatCount(n: number): string {
  return n.toLocaleString('en-US');
}

/** A rate from 0 to 1 as a percentage with one decimal. */
export function formatPercent(rate: number): string {
  return `${(rate * 100).toFixed(1)}%`;
}

export function ordinal(place: number): string {
  if (place === 1) return '1st';
  if (place === 2) return '2nd';
  if (place === 3) return '3rd';
  return `${place.toString()}th`;
}

/** The name of a deck of the run's deck table, numbered when the pack has no names. */
export function deckLabel(deckNames: string[], deck: number): string {
  const name = deckNames[deck];
  return name !== undefined && name !== '' ? name : `Deck ${(deck + 1).toString()}`;
}

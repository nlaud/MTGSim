export function formatCount(n: number): string {
  return n.toLocaleString('en-US');
}

export function formatPercent(rate: number): string {
  return `${(rate * 100).toFixed(1)}%`;
}

export function ordinal(place: number): string {
  if (place === 1) return '1st';
  if (place === 2) return '2nd';
  if (place === 3) return '3rd';
  return `${place.toString()}th`;
}

export function deckLabel(deckNames: string[], deck: number): string {
  const name = deckNames[deck];
  return name !== undefined && name !== '' ? name : `Deck ${(deck + 1).toString()}`;
}

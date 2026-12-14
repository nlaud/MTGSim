export function newDeckName(taken: readonly string[]): string {
  const names = new Set(taken);
  if (!names.has('New Deck')) return 'New Deck';
  let n = 2;
  while (names.has(`New Deck ${n.toString()}`)) n++;
  return `New Deck ${n.toString()}`;
}

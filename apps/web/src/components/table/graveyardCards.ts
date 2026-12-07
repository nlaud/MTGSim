/** The label of the button that answers: none, or how many cards go. */
export function exileLabel(count: number): string {
  if (count === 0) return 'Exile none';
  return count === 1 ? 'Exile 1 card' : `Exile ${count.toString()} cards`;
}

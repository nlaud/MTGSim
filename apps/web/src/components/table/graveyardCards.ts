/** The label of the button that answers: none, or how many cards go. */
export function exileLabel(count: number): string {
  if (count === 0) return 'Exile none';
  return count === 1 ? 'Exile 1 card' : `Exile ${count.toString()} cards`;
}

/** What the dialog says about how many cards can be chosen. */
export function limitHint(max: number | undefined): string {
  if (max === undefined) return 'Any number of cards.';
  return max === 1 ? 'Up to 1 card.' : `Up to ${max.toString()} cards.`;
}

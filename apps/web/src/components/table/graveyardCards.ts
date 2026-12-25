export function exileLabel(count: number, required = false): string {
  if (count === 0) return required ? 'Exile' : 'Exile none';
  return count === 1 ? 'Exile 1 card' : `Exile ${count.toString()} cards`;
}

export function dredgeLabel(mills: number | undefined): string {
  if (mills === undefined) return 'Draw a card';
  return `Dredge: mill ${mills.toString()} card${mills === 1 ? '' : 's'}`;
}

export function limitHint(
  max: number | undefined,
  minCards = 0,
  minManaValue = 0,
  selectedCards = 0,
  selectedManaValue = 0,
): string {
  if (minManaValue > 0) {
    return `Mana value: ${selectedManaValue.toString()} / ${minManaValue.toString()}+`;
  }
  if (minCards > 0) {
    const atLeast = max === minCards ? '' : '+';
    return `Selected: ${selectedCards.toString()} / ${minCards.toString()}${atLeast} card${minCards === 1 ? '' : 's'}`;
  }
  if (max === undefined) return 'Any number of cards.';
  return max === 1 ? 'Up to 1 card.' : `Up to ${max.toString()} cards.`;
}

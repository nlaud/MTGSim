import type { ChosenValue } from '../../generated/ChosenValue';

function capitalize(word: string): string {
  return word.charAt(0).toUpperCase() + word.slice(1);
}

/** The name an option shows on its button. */
export function namedOptionLabel(
  option: ChosenValue,
  playerNames: readonly string[],
  words: readonly string[] = [],
): string {
  switch (option.kind) {
    case 'word':
      return capitalize(words[option.index] ?? 'choice');
    case 'color':
      return capitalize(option.color);
    case 'cardType':
      return capitalize(option.cardType);
    case 'paid':
      return option.paid ? 'Pay' : 'Do not pay';
    case 'amount':
      return String(option.amount);
    case 'player':
      return playerNames[option.seat] ?? `Player ${String(option.seat + 1)}`;
  }
}

/** What the player is asked to choose, from the kind of the first option. */
export function namedChoiceTitle(options: readonly ChosenValue[]): string {
  switch (options[0]?.kind) {
    case 'color':
      return 'Choose a color';
    case 'cardType':
      return 'Choose a card type';
    case 'player':
      return 'Choose an opponent';
    case 'word':
      return 'Choose a word';
    case 'paid':
      return 'Pay the cost?';
    default:
      return 'Choose';
  }
}

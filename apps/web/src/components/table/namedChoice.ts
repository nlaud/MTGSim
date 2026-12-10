import type { ChosenValue } from '../../generated/ChosenValue';
import type { EnterCharacteristicOption } from '../../generated/EnterCharacteristicOption';
import type { NamedChoiceKind } from '../../generated/NamedChoiceKind';

function titleWord(text: string): string {
  if (!text) return text;
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function formatKeyword(kw: string): string {
  return kw.replace(/([a-z])([A-Z])/g, '$1 $2').toLowerCase();
}

/** One set of characteristics a permanent can enter with (rule 208.2b). */
function formatCharacteristics(option: EnterCharacteristicOption): string {
  const parts: string[] = [`${String(option.power)}/${String(option.toughness)}`];
  // An option without colors leaves the colors of the permanent as they are.
  parts.push(...option.colors);
  if (option.subtypes.length > 0) {
    parts.push(...option.subtypes.map(titleWord));
  }
  if (option.keywords.length > 0) {
    parts.push(`with ${option.keywords.map(formatKeyword).join(', ')}`);
  }
  return parts.join(' ');
}

/** The name an option shows on its button. */
export function namedOptionLabel(
  option: ChosenValue,
  playerNames: readonly string[],
  words: readonly string[] = [],
): string {
  switch (option.kind) {
    case 'color':
      return titleWord(option.color);
    case 'cardType':
      return titleWord(option.cardType);
    case 'creatureType':
      return option.creatureType;
    case 'cardName':
      return option.name;
    case 'characteristics':
      return formatCharacteristics(option.option);
    case 'player':
      return playerNames[option.seat] ?? `Seat ${String(option.seat + 1)}`;
    case 'word': {
      const word = words[option.index];
      return word ? titleWord(word) : `Option ${String(option.index + 1)}`;
    }
    case 'paid':
      return option.paid ? 'Pay' : 'Do not pay';
    case 'amount':
      return String(option.amount);
    case 'object':
      return 'Permanent';
  }
}

/** What the player does while the question is open, for the line above the pass button. */
export function namedChoiceStatus(
  options: readonly ChosenValue[],
  choiceKind: NamedChoiceKind | null | undefined,
  sourceName: string,
): string {
  if (options[0]?.kind === 'paid') {
    return `decides whether to pay for ${sourceName}`;
  }
  const what = namedChoiceTitle(options, choiceKind).replace(/^(Choose|Make) /, '');
  return `chooses ${what === 'a choice' ? 'a value' : what} for ${sourceName}`;
}

/** What the player is asked to choose, from the kind of choice or of the first option. */
export function namedChoiceTitle(
  options: readonly ChosenValue[],
  choiceKind?: NamedChoiceKind | null,
): string {
  if (choiceKind?.kind === 'cardName') {
    return 'Choose a card name';
  }
  if (choiceKind?.kind === 'creatureType') {
    return 'Choose a creature type';
  }
  if (choiceKind?.kind === 'protector') {
    return 'Choose a protector';
  }
  const first = options[0];
  if (!first) {
    return 'Make a choice';
  }
  switch (first.kind) {
    case 'color':
      return 'Choose a color';
    case 'cardType':
      return 'Choose a card type';
    case 'creatureType':
      return 'Choose a creature type';
    case 'cardName':
      return 'Choose a card name';
    case 'characteristics':
      return 'Choose characteristics';
    case 'player':
      return 'Choose an opponent';
    case 'object':
      return 'Choose a permanent';
    case 'word':
      return 'Choose a word';
    case 'paid':
      return 'Pay the cost?';
    case 'amount':
      return 'Choose a number';
  }
}

import { ALL_FORMATS } from '../../formats';
import type { DeckSummary } from '../../generated/DeckSummary';
import type { FormatKey } from '../../generated/FormatKey';

export interface DeckEntry {
  id: number;
  slug: string;
}

export interface FormatGroup {
  format: FormatKey;
  decks: DeckSummary[];
}

export function decksByFormat(decks: DeckSummary[]): FormatGroup[] {
  return ALL_FORMATS.map((format) => ({
    format,
    decks: decks
      .filter((deck) => deck.format === format)
      .sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' })),
  })).filter((group) => group.decks.length > 0);
}

export function sharedFormat(decks: (DeckSummary | undefined)[]): FormatKey {
  const first = decks[0]?.format;
  return first !== undefined && decks.every((deck) => deck?.format === first) ? first : 'freeform';
}

export function deckLabel(deck: DeckSummary | undefined, entries: DeckEntry[], index: number) {
  const name = deck?.name ?? entries[index]?.slug ?? '';
  const slug = entries[index]?.slug;
  const copies = entries.filter((entry) => entry.slug === slug).length;
  if (copies < 2) return name;
  const copy = entries.slice(0, index + 1).filter((entry) => entry.slug === slug).length;
  return `${name} (${copy.toString()})`;
}

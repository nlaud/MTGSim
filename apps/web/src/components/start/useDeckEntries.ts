import { useRef, useState } from 'react';
import type { DeckSummary } from '../../generated/DeckSummary';
import type { DeckEntry } from './deckChoices';

export function firstTwoDecks(decks: DeckSummary[] | null): string[] {
  const first = decks?.[0];
  return first ? [first.slug, decks[1]?.slug ?? first.slug] : [];
}

export function useDeckEntries(initial: string[]) {
  const [edited, setEdited] = useState<DeckEntry[] | null>(null);
  const nextId = useRef(0);
  const entries = edited ?? initial.map((slug, i) => ({ id: -i - 1, slug }));

  const edit = (change: (list: DeckEntry[]) => DeckEntry[]) => {
    setEdited((current) => change(current ?? entries));
  };
  return {
    entries,
    add: (slug: string) => {
      const id = nextId.current++;
      edit((list) => [...list, { id, slug }]);
    },
    swap: (id: number, slug: string) => {
      edit((list) => list.map((entry) => (entry.id === id ? { ...entry, slug } : entry)));
    },
    remove: (id: number) => {
      edit((list) => list.filter((entry) => entry.id !== id));
    },
    keepFirst: (count: number) => {
      if (entries.length > count) edit((list) => list.slice(0, count));
    },
  };
}

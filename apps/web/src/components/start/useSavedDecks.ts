import { useEffect, useState } from 'react';
import { listDecks } from '../../api';
import type { DeckSummary } from '../../generated/DeckSummary';

export function useSavedDecks() {
  const [decks, setDecks] = useState<DeckSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    listDecks().then(
      (list) => {
        if (!cancelled) setDecks(list);
      },
      (err: unknown) => {
        if (!cancelled) setError(err instanceof Error ? err.message : 'Failed to list decks');
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  return { decks, error };
}

import { useEffect, useState } from 'react';
import { fetchPackInfo, type GameSource } from '../api';
import type { PackInfo } from '../generated/PackInfo';
import { formatCount } from './runFormat';

/** The pack facts under the title of a game list. */
export function packFacts(info: PackInfo): string {
  const decks = info.deckSizes.length;
  return `${formatCount(info.gameCount)} kept games, ${info.playerCount.toString()} seats, ${decks.toString()} ${decks === 1 ? 'deck' : 'decks'}, bots ${info.botNames.join(', ')}`;
}

/** Loads the header of a run or uploaded pack. */
export function usePackInfo(source: GameSource, reload = 0) {
  const [info, setInfo] = useState<PackInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    fetchPackInfo(source).then(
      (loaded) => {
        if (!cancelled) {
          setInfo(loaded);
          setError(null);
        }
      },
      (err: unknown) => {
        if (!cancelled) setError(err instanceof Error ? err.message : 'Failed to open the run');
      },
    );
    return () => {
      cancelled = true;
    };
  }, [source, reload]);
  return { info, error };
}

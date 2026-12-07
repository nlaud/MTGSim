import { useEffect, useRef, useState } from 'react';
import type { RandomResult } from '../../generated/RandomResult';
import { DieTile } from './DiceDialogs';
import { describeRandomResult } from './randomResults';

interface RandomResultsOverlayProps {
  results: RandomResult[];
  playerNames: string[];
}

/** How long a fresh result stays on the table. */
const SHOW_MS = 4500;

/**
 * Shows each new coin flip and die roll on the table for a few seconds, so that every player
 * sees the result of the randomness (rules 705 and 706). Results that exist when the table
 * opens (a game in progress, a replay frame) are not shown again.
 */
export function RandomResultsOverlay({ results, playerNames }: RandomResultsOverlayProps) {
  const lastSeen = useRef<number | null>(null);
  const [shown, setShown] = useState<{ result: RandomResult; at: number }[]>([]);

  useEffect(() => {
    const newest = results.length > 0 ? (results[results.length - 1]?.seq ?? -1) : -1;
    if (lastSeen.current === null) {
      lastSeen.current = newest;
      return;
    }
    const seen = lastSeen.current;
    const fresh = results.filter((r) => r.seq > seen);
    lastSeen.current = Math.max(seen, newest);
    if (fresh.length === 0) return;
    const at = Date.now();
    setShown((prev) => [...prev, ...fresh.map((result) => ({ result, at }))]);
    window.setTimeout(() => {
      setShown((prev) => prev.filter((s) => Date.now() - s.at < SHOW_MS));
    }, SHOW_MS + 50);
  }, [results]);

  if (shown.length === 0) return null;
  return (
    <div className="random-results" role="status" aria-label="Coin flips and die rolls">
      {shown.map(({ result }) => {
        const name = playerNames[result.seat] ?? `Seat ${(result.seat + 1).toString()}`;
        const text = describeRandomResult(result, name);
        return (
          <div key={result.seq} className="random-result">
            {result.kind === 'coin' ? (
              <span className={`coin-face coin-${result.coin ?? 'heads'} coin-flipped`}>
                <span className="coin-letter">{result.coin === 'tails' ? 'T' : 'H'}</span>
              </span>
            ) : (
              <DieTile sides={result.sides} value={result.result} label={text} />
            )}
            <span className="random-result-text">{text}</span>
          </div>
        );
      })}
    </div>
  );
}

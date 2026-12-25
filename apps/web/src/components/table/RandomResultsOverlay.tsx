import type { RandomResult } from '../../generated/RandomResult';
import { DieTile } from './DiceDialogs';
import { describeRandomResult } from './randomResults';
import { useFreshEvents } from './useFreshEvents';

interface RandomResultsOverlayProps {
  results: RandomResult[];
  playerNames: string[];
}

const SHOW_MS = 4500;

export function RandomResultsOverlay({ results, playerNames }: RandomResultsOverlayProps) {
  const shown = useFreshEvents(results, SHOW_MS);

  if (shown.length === 0) return null;
  return (
    <div className="random-results" role="status" aria-label="Coin flips and die rolls">
      {shown.map((result) => {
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

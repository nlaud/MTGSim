import type { RandomResult } from '../../generated/RandomResult';

/** What a result says, for the screen reader and the tooltip. */
export function describeRandomResult(r: RandomResult, name: string): string {
  if (r.kind === 'coin') {
    const side = r.coin === 'tails' ? 'tails' : 'heads';
    const outcome = r.won === true ? ', wins the flip' : r.won === false ? ', loses the flip' : '';
    return `${name} flips ${side}${outcome}`;
  }
  const modified = r.natural === r.result ? '' : ` (natural ${r.natural.toString()})`;
  return `${name} rolls a d${r.sides.toString()}: ${r.result.toString()}${modified}`;
}

import type { ManaColor } from '../../generated/ManaColor';
import type { ManaCost } from '../../generated/ManaCost';

const LETTER: Record<ManaColor, string> = {
  white: 'W',
  blue: 'U',
  black: 'B',
  red: 'R',
  green: 'G',
  colorless: 'C',
};

export function addManaCosts(sum: ManaCost, more: ManaCost, times: number): ManaCost {
  const repeat = <T>(symbols: T[]) => Array.from({ length: times }, () => symbols).flat();
  return {
    generic: sum.generic + more.generic * times,
    white: sum.white + more.white * times,
    blue: sum.blue + more.blue * times,
    black: sum.black + more.black * times,
    red: sum.red + more.red * times,
    green: sum.green + more.green * times,
    colorless: sum.colorless + more.colorless * times,
    snow: sum.snow + more.snow * times,
    x: sum.x + more.x * times,
    hybrid: [...sum.hybrid, ...repeat(more.hybrid)],
    phyrexian: [...sum.phyrexian, ...repeat(more.phyrexian)],
  };
}

export function phyrexianSymbol(color: ManaColor): string {
  return `{${LETTER[color]}/P}`;
}

export function formatManaCost(cost: ManaCost): string {
  const parts: string[] = [];
  parts.push('{X}'.repeat(cost.x));
  if (cost.generic > 0) parts.push(`{${cost.generic.toString()}}`);
  for (const [a, b] of cost.hybrid) parts.push(`{${LETTER[a]}/${LETTER[b]}}`);
  parts.push('{S}'.repeat(cost.snow));
  for (const c of cost.phyrexian) parts.push(phyrexianSymbol(c));
  parts.push('{W}'.repeat(cost.white));
  parts.push('{U}'.repeat(cost.blue));
  parts.push('{B}'.repeat(cost.black));
  parts.push('{R}'.repeat(cost.red));
  parts.push('{G}'.repeat(cost.green));
  parts.push('{C}'.repeat(cost.colorless));
  return parts.join('') || '{0}';
}

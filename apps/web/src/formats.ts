import type { FormatInfo } from './generated/FormatInfo';
import type { FormatKey } from './generated/FormatKey';

export const ALL_FORMATS: FormatKey[] = [
  'standard',
  'pioneer',
  'modern',
  'legacy',
  'vintage',
  'pauper',
  'commander',
  'brawl',
  'freeform',
];

export const FORMAT_LABELS: Record<FormatKey, string> = {
  standard: 'Standard',
  pioneer: 'Pioneer',
  modern: 'Modern',
  legacy: 'Legacy',
  vintage: 'Vintage',
  pauper: 'Pauper',
  commander: 'Commander',
  brawl: 'Brawl',
  freeform: 'Freeform',
};

export function seatRange(info: FormatInfo | undefined): number[] {
  const min = Math.max(2, info?.minPlayers ?? 2);
  const max = Math.max(min, info?.maxPlayers ?? 4);
  return Array.from({ length: max - min + 1 }, (_, i) => min + i);
}

export function defaultSeats(format: FormatKey): number {
  return format === 'commander' || format === 'brawl' ? 4 : 2;
}

export function hasCommanders(info: FormatInfo | undefined): boolean {
  return info?.deck.commander != null;
}

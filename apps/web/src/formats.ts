import type { FormatInfo } from './generated/FormatInfo';
import type { FormatKey } from './generated/FormatKey';

/** Every format in the order the app lists them. */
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

/** The seat counts a format allows, 2 at least: a game needs an opponent. */
export function seatRange(info: FormatInfo | undefined): number[] {
  const min = Math.max(2, info?.minPlayers ?? 2);
  const max = Math.max(min, info?.maxPlayers ?? 4);
  return Array.from({ length: max - min + 1 }, (_, i) => min + i);
}

/** The seat count a new game of a format starts with: Commander and Brawl pods have four. */
export function defaultSeats(format: FormatKey): number {
  return format === 'commander' || format === 'brawl' ? 4 : 2;
}

/** Whether a format plays with commanders (the Commander and Brawl presets). */
export function hasCommanders(info: FormatInfo | undefined): boolean {
  return info?.deck.commander != null;
}

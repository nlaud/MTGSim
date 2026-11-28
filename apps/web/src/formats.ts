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
  freeform: 'Freeform',
};

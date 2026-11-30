import type { SupportStatus } from '../generated/SupportStatus';

/** How the deck screen and the card viewer show the engine support of a card. */
export interface SupportFlag {
  /** The short badge text under a deck tile. */
  short: string;
  /** The longer text in the card viewer. */
  label: string;
  /** The extra class of the `.flag` badge. */
  tone: 'ok' | 'warn' | 'missing' | 'planned-out';
  /** Why the card is not fully supported, or null when it is. */
  reason: string | null;
}

export function supportFlag(status: SupportStatus): SupportFlag {
  switch (status.status) {
    case 'implemented':
      return { short: 'Implemented', label: 'Implemented', tone: 'ok', reason: null };
    case 'partial':
      return {
        short: 'Partial',
        label: 'Partially implemented',
        tone: 'warn',
        reason: status.reason,
      };
    case 'unimplemented':
      return {
        short: 'Not impl.',
        label: 'Not implemented',
        tone: 'missing',
        reason: status.reason,
      };
    case 'notPlanned':
      return {
        short: 'Not planned',
        label: 'Not planned',
        tone: 'planned-out',
        reason: status.reason,
      };
  }
}

import type { SupportStatus } from '../generated/SupportStatus';

export interface SupportFlag {
  short: string;
  label: string;
  tone: 'ok' | 'warn' | 'missing' | 'planned-out';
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

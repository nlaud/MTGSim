import type { DecisionRequest } from '../../generated/DecisionRequest';
import { formatCardText } from './abilitySummary';

export interface AskerText {
  name: string;
  text: string;
}

export function askerText(request: DecisionRequest | null | undefined): AskerText | undefined {
  if (!request || !('text' in request) || request.text === '') return undefined;
  return {
    name: formatCardText(request.sourceName),
    text: formatCardText(request.text, request.sourceName),
  };
}

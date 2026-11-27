import type { DecisionRequest } from '../../generated/DecisionRequest';
import { formatCardText } from './abilitySummary';

/** The spell or ability that asks a question, and its rules text, as the stack shows it. */
export interface AskerText {
  name: string;
  text: string;
}

/**
 * The spell or ability that asks `request`, with its rules text, for a question that shows it,
 * such as a question about targets or a "you may" ability. Nothing when the text is unknown.
 */
export function askerText(request: DecisionRequest | null | undefined): AskerText | undefined {
  if (!request || !('text' in request) || request.text === '') return undefined;
  return {
    name: formatCardText(request.sourceName),
    text: formatCardText(request.text, request.sourceName),
  };
}

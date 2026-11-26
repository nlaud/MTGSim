import type { DecisionRequest } from '../../generated/DecisionRequest';

/**
 * Whether the table may offer Cancel for a request. The engine decides: only the questions of
 * casting a spell or activating an ability can be undone, and every other request is a choice
 * the player must make, so it has no `cancellable` flag of its own.
 */
export function canCancel(request: DecisionRequest | null | undefined): boolean {
  if (!request) return false;
  return 'cancellable' in request && request.cancellable;
}

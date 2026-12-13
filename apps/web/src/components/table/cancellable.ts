import type { DecisionRequest } from '../../generated/DecisionRequest';

export function canCancel(request: DecisionRequest | null | undefined): boolean {
  if (!request) return false;
  return 'cancellable' in request && request.cancellable;
}

import type { DecisionRequest } from '../../generated/DecisionRequest';

export function canCancel(request: DecisionRequest | null | undefined): boolean {
  if (!request) return false;
  if (declineLabel(request) !== null) return false;
  return 'cancellable' in request && request.cancellable;
}

export function declineLabel(request: DecisionRequest | null | undefined): string | null {
  if (request?.kind !== 'choosePermanent') return null;
  switch (request.purpose.kind) {
    case 'exploit':
      return "Don't exploit";
    case 'enlist':
      return "Don't enlist";
    case 'encode':
      return "Don't encode";
    case 'harmonize':
      return request.purpose.mayDecline ? "Don't tap a creature" : null;
    default:
      return null;
  }
}

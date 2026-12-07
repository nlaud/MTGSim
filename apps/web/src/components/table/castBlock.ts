import type { CastBlock } from '../../generated/CastBlock';

/** What the table tells the player about a card in hand that cannot be played or cast now. */
const BLOCK_TEXT: Record<CastBlock, string> = {
  wrongTiming: 'Wrong timing: only in your main phase, with an empty stack',
  landAlreadyPlayed: 'You already played a land this turn',
  notEnoughMana: 'Not enough mana',
  noLegalModes: 'Not enough modes have a legal target',
  noLegalTargets: 'No legal target',
  cannotPayCost: 'An additional cost cannot be paid',
  prohibited: 'An effect prevents you from casting this spell',
  needsLegend: 'Needs a legendary creature or planeswalker you control',
};

/** Shown when the seat does not hold priority, so it cannot play or cast anything. */
export const NO_PRIORITY_TEXT = 'You do not have priority';

/** Shown for a card the engine gave no reason for. */
export const UNKNOWN_BLOCK_TEXT = 'This card cannot be cast right now';

export function castBlockText(reason: CastBlock | null): string {
  return reason === null ? UNKNOWN_BLOCK_TEXT : BLOCK_TEXT[reason];
}

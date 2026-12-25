import type { CastBlock } from '../../generated/CastBlock';

const BLOCK_TEXT: Record<CastBlock, string> = {
  wrongTiming: 'Wrong timing: only in your main phase, with an empty stack',
  plottedThisTurn: 'Plotted this turn: cast it on a later turn',
  warpedThisTurn: 'Warped this turn: cast it on a later turn',
  foretoldThisTurn: 'Foretold this turn: cast it on a later turn',
  landAlreadyPlayed: 'You already played a land this turn',
  notEnoughMana: 'Not enough mana',
  noLegalModes: 'Not enough modes have a legal target',
  noLegalTargets: 'No legal target',
  cannotPayCost: 'An additional cost cannot be paid',
  splitSecond: 'A spell with split second is on the stack',
  prohibited: 'An effect prevents you from casting this spell',
  needsLegend: 'Needs a legendary creature or planeswalker you control',
};

export const NO_PRIORITY_TEXT = 'You do not have priority';

export const UNKNOWN_BLOCK_TEXT = 'This card cannot be cast right now';

export function castBlockText(reason: CastBlock | null): string {
  return reason === null ? UNKNOWN_BLOCK_TEXT : BLOCK_TEXT[reason];
}

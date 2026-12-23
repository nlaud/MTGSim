const RING_ABILITIES = [
  'The Ring-bearer is legendary. Creatures with greater power cannot block it.',
  'When the Ring-bearer attacks, draw a card, then discard a card.',
  'When a creature blocks the Ring-bearer, its controller sacrifices it at end of combat.',
  'When the Ring-bearer deals combat damage to a player, each opponent loses 3 life.',
] as const;

export const RING_EMBLEM_NAME = 'The Ring';

export function ringLevel(emblemAbilities: number): number {
  return Math.min(emblemAbilities + 1, RING_ABILITIES.length);
}

export function ringNotes(level: number): string[] {
  return [
    `${RING_EMBLEM_NAME}: ${level.toString()} of ${RING_ABILITIES.length.toString()} abilities`,
    ...RING_ABILITIES.slice(0, level).map((text, index) => `${(index + 1).toString()}: ${text}`),
  ];
}

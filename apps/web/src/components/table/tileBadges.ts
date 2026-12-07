import type { Ability } from '../../generated/Ability';
import type { CounterKind } from '../../generated/CounterKind';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import { formatQty } from '../cardStackUtils';

/** A small label on a battlefield tile. */
export interface TileBadge {
  /** Picks the color. */
  kind: 'defense' | 'lore' | 'stun' | 'shield' | 'protector' | 'control';
  text: string;
  title: string;
}

/**
 * How each kind of counter shows on a tile. A kind whose value is `null` has its own badge
 * elsewhere (loyalty, +1/+1 and -1/-1 in BattlefieldTile, defense and lore below). The record
 * is exhaustive over CounterKind, so a new engine counter kind fails to compile until it is
 * placed here.
 */
const SIMPLE_COUNTER_BADGES: Record<
  CounterKind,
  { kind: 'stun' | 'shield'; label: string; title: (n: string) => string } | null
> = {
  p1P1: null,
  m1M1: null,
  loyalty: null,
  defense: null,
  lore: null,
  stun: {
    kind: 'stun',
    label: 'Stun',
    title: (n) => `Stun counters: ${n}, removed instead of untapping`,
  },
  shield: {
    kind: 'shield',
    label: 'Shield',
    title: (n) => `Shield counters: ${n}, removed instead of damage or destruction`,
  },
};

const seatLabel = (seat: number) => `Seat ${(seat + 1).toString()}`;

/** How many chapters a Saga has: the highest chapter that one of its abilities triggers on. */
export function sagaChapterCount(abilities: readonly Ability[]): number | null {
  let last: number | null = null;
  for (const ability of abilities) {
    if (!('triggered' in ability)) continue;
    const trigger = ability.triggered.trigger;
    if (!('event' in trigger)) continue;
    const event = trigger.event.event;
    if (typeof event === 'string' || !('sagaChapter' in event)) continue;
    const chapter = event.sagaChapter.chapter;
    if (chapter !== null && (last === null || chapter > last)) last = chapter;
  }
  return last;
}

/**
 * The badges of a permanent beyond its loyalty and its +1/+1 counters: defense on a battle,
 * lore on a Saga with its chapter, the protector of a battle, and who owns a permanent that
 * another player controls.
 */
export function tileBadges(group: GroupView | Group): TileBadge[] {
  const state = group.state;
  const badges: TileBadge[] = [];
  const defense = state.counters.defense;
  if (defense !== undefined) {
    badges.push({
      kind: 'defense',
      text: `Defense ${formatQty(defense)}`,
      title: `Defense: ${formatQty(defense)}`,
    });
  }
  const lore = state.counters.lore;
  if (lore !== undefined) {
    const chapters = 'abilities' in state ? sagaChapterCount(state.abilities) : null;
    badges.push({
      kind: 'lore',
      text:
        chapters === null
          ? `Lore ${formatQty(lore)}`
          : `Lore ${formatQty(lore)}/${chapters.toString()}`,
      title:
        chapters === null
          ? `Lore counters: ${formatQty(lore)}`
          : `Chapter ${formatQty(lore)} of ${chapters.toString()}`,
    });
  }
  for (const counterKind of Object.keys(SIMPLE_COUNTER_BADGES) as CounterKind[]) {
    const spec = SIMPLE_COUNTER_BADGES[counterKind];
    const count = state.counters[counterKind];
    if (spec !== null && count !== undefined) {
      badges.push({
        kind: spec.kind,
        text: `${spec.label} ${formatQty(count)}`,
        title: spec.title(formatQty(count)),
      });
    }
  }
  if (state.protector !== null) {
    badges.push({
      kind: 'protector',
      text: `Prot Seat ${(state.protector + 1).toString()}`,
      title: `Protected by ${seatLabel(state.protector)}`,
    });
  }
  if (state.controller !== state.owner) {
    badges.push({
      kind: 'control',
      text: `Of S${(state.owner + 1).toString()}`,
      title: `${seatLabel(state.controller)} controls this. ${seatLabel(state.owner)} owns it.`,
    });
  }
  return badges;
}

import type { Ability } from '../../generated/Ability';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import { formatQty } from '../cardStackUtils';

/** A small label on a battlefield tile. */
export interface TileBadge {
  /** Picks the color. */
  kind: 'defense' | 'lore' | 'protector' | 'control';
  text: string;
  title: string;
}

const seatLabel = (seat: number) => `Seat ${(seat + 1).toString()}`;

/** How many chapters a Saga has: the highest chapter that one of its abilities triggers on. */
export function sagaChapterCount(abilities: readonly Ability[]): number | null {
  let last: number | null = null;
  for (const ability of abilities) {
    if (!('triggered' in ability)) continue;
    const trigger = ability.triggered.trigger;
    if (!('event' in trigger) || !('sagaChapter' in trigger.event.event)) continue;
    const chapter = trigger.event.event.sagaChapter.chapter;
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
      text: `Def ${formatQty(defense)}`,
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
          : `Ch ${formatQty(lore)}/${chapters.toString()}`,
      title:
        chapters === null
          ? `Lore counters: ${formatQty(lore)}`
          : `Chapter ${formatQty(lore)} of ${chapters.toString()}`,
    });
  }
  if (state.protector !== null) {
    badges.push({
      kind: 'protector',
      text: `Prot S${(state.protector + 1).toString()}`,
      title: `Protector: ${seatLabel(state.protector)} defends this battle`,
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

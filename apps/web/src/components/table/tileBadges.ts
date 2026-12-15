import type { Ability } from '../../generated/Ability';
import type { CounterKind } from '../../generated/CounterKind';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import { formatQty } from '../cardStackUtils';
import { sectorName } from './boardPick';
import { classLevelCount } from './classLevel';

export interface TileBadge {
  kind:
    | 'defense'
    | 'lore'
    | 'stun'
    | 'shield'
    | 'finality'
    | 'hone'
    | 'keyword'
    | 'sticker'
    | 'protector'
    | 'control'
    | 'sector'
    | 'dice'
    | 'level'
    | 'class'
    | 'solved'
    | 'charge'
    | 'prepared'
    | 'chosen'
    | 'flipped'
    | 'merged'
    | 'lights';
  text: string;
  title: string;
}

type CounterBadgeSpec = {
  kind: 'stun' | 'shield' | 'level' | 'charge' | 'finality' | 'hone';
  label: string;
  title: (n: string) => string;
} | null;

type PlainCounterKind = Exclude<CounterKind, `keyword:${string}`>;

const SIMPLE_COUNTER_BADGES: Record<PlainCounterKind, CounterBadgeSpec> = {
  p1P1: null,
  m1M1: null,
  loyalty: null,
  defense: null,
  lore: null,
  poison: null,
  energy: null,
  experience: null,
  ticket: null,
  rad: null,
  finality: {
    kind: 'finality',
    label: 'Finality',
    title: (n) => `Finality counters: ${n}, exiled instead of dying`,
  },
  hone: {
    kind: 'hone',
    label: 'Hone',
    title: (n) => `Hone counters: ${n}, +1/+0 for the creature it is attached to`,
  },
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
  charge: {
    kind: 'charge',
    label: 'Charge',
    title: (n) => `Charge counters: ${n}. The station symbols of this permanent count them.`,
  },
  level: {
    kind: 'level',
    label: 'Level',
    title: (n) => `Level counters: ${n}. The level symbols of this creature count them.`,
  },
};

const seatLabel = (seat: number) => `Seat ${(seat + 1).toString()}`;

export function sagaChapterCount(abilities: readonly Ability[]): number | null {
  let last: number | null = null;
  for (const ability of abilities) {
    if (!('triggered' in ability)) continue;
    const trigger = ability.triggered.trigger;
    if (typeof trigger === 'string' || !('event' in trigger)) continue;
    const event = trigger.event.event;
    if (typeof event === 'string' || !('sagaChapter' in event)) continue;
    const chapter = event.sagaChapter.chapter;
    if (chapter !== null && (last === null || chapter > last)) last = chapter;
  }
  return last;
}

export function stationThresholds(abilities: readonly Ability[]): number[] {
  const found = new Set<number>();
  const visit = (condition: unknown) => {
    if (typeof condition !== 'object' || condition === null) return;
    if ('counterRange' in condition) {
      const range = condition.counterRange as { counter: string; min: number };
      if (range.counter === 'charge') found.add(range.min);
    } else if ('all' in condition) {
      for (const inner of condition.all as unknown[]) visit(inner);
    }
  };
  for (const ability of abilities) {
    if ('static' in ability) visit(ability.static.condition);
  }
  return [...found].sort((a, b) => a - b);
}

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
  if ('classLevel' in state && state.classLevel > 0) {
    const levels = 'abilities' in state ? classLevelCount(state.abilities) : null;
    const text =
      levels === null
        ? `Level ${state.classLevel.toString()}`
        : `Level ${state.classLevel.toString()}/${levels.toString()}`;
    badges.push({ kind: 'class', text, title: `Class ${text.toLowerCase()}` });
  }
  if ('solved' in state && state.solved) {
    badges.push({ kind: 'solved', text: 'Solved', title: 'This Case is solved' });
  }
  if ('prepared' in state && state.prepared) {
    badges.push({
      kind: 'prepared',
      text: 'Prepared',
      title: 'Prepared: its controller may cast a copy of its prepare spell',
    });
  }
  if ('chosenText' in state && state.chosenText) {
    const text = `Chosen: ${state.chosenText}`;
    badges.push({ kind: 'chosen', text, title: text });
  }
  if ('notedCardName' in state && state.notedCardName) {
    const text = `Noted: ${state.notedCardName}`;
    badges.push({ kind: 'chosen', text, title: text });
  }
  if ('attractionLights' in state && state.attractionLights.length > 0) {
    const lights = state.attractionLights.join(', ');
    badges.push({
      kind: 'lights',
      text: `Lights ${lights}`,
      title: `Lit numbers: ${lights}`,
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
  for (const [counterKind, count] of Object.entries(state.counters)) {
    if (count === undefined) continue;
    if (counterKind.startsWith('keyword:')) {
      const keyword = counterKind.slice('keyword:'.length);
      badges.push({
        kind: 'keyword',
        text: `${keyword} ${formatQty(count)}`,
        title: `${keyword} counters: ${formatQty(count)}, the permanent has ${keyword}`,
      });
      continue;
    }
    const spec = SIMPLE_COUNTER_BADGES[counterKind as PlainCounterKind] as
      CounterBadgeSpec | undefined;
    if (spec) {
      const steps =
        counterKind === 'charge' && 'abilities' in state ? stationThresholds(state.abilities) : [];
      const last = steps.at(-1);
      const shown =
        last === undefined ? formatQty(count) : `${formatQty(count)}/${last.toString()}`;
      badges.push({
        kind: spec.kind,
        text: `${spec.label} ${shown}`,
        title:
          steps.length > 0
            ? `${spec.title(formatQty(count))} Symbols at ${steps.join(', ')}.`
            : spec.title(formatQty(count)),
      });
    }
  }
  if (state.stickers.length > 0) {
    const n = state.stickers.length.toString();
    badges.push({
      kind: 'sticker',
      text: `Stickers ${n}`,
      title: `${n} sticker${state.stickers.length === 1 ? '' : 's'} on this permanent`,
    });
  }
  if (state.protector !== null) {
    badges.push({
      kind: 'protector',
      text: `Prot Seat ${(state.protector + 1).toString()}`,
      title: `Protected by ${seatLabel(state.protector)}`,
    });
  }
  if (state.sector !== null) {
    const label = sectorName(state.sector);
    badges.push({
      kind: 'sector',
      text: label,
      title: `Sector ${label}`,
    });
  }
  if (state.storedDieRolls.length > 0) {
    const results = state.storedDieRolls.map(([, result]) => result.toString()).join(', ');
    badges.push({
      kind: 'dice',
      text: `Dice ${results}`,
      title: `Stored die results: ${results}`,
    });
  }
  if ('flipped' in state && state.flipped) {
    badges.push({
      kind: 'flipped',
      text: 'Flipped',
      title: 'This flip card has flipped. It stays flipped while it is on the battlefield.',
    });
  }
  if ('merged' in state && state.merged.length > 0) {
    badges.push({
      kind: 'merged',
      text: `Merged ${(state.merged.length + 1).toString()}`,
      title: `One permanent made of ${(state.merged.length + 1).toString()} cards. The top card gives its characteristics, and it has the abilities of every card.`,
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

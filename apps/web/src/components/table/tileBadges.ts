import type { Ability } from '../../generated/Ability';
import type { CounterKind } from '../../generated/CounterKind';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import { formatQty } from '../cardStackUtils';
import { sectorName } from './sectorName';
import { classLevelCount } from './classLevel';
import { turnUpCost } from './describeCost';

export interface TileBadge {
  kind:
    | 'defense'
    | 'lore'
    | 'stun'
    | 'shield'
    | 'finality'
    | 'hone'
    | 'sticker'
    | 'protector'
    | 'enchants'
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
    | 'lights'
    | 'goaded'
    | 'regen'
    | 'detained'
    | 'monstrous'
    | 'saddled'
    | 'renowned'
    | 'exerted'
    | 'ring-bearer'
    | 'suspected'
    | 'harnessed'
    | 'unearthed'
    | 'haunted'
    | 'encoded'
    | 'time'
    | 'age'
    | 'fade'
    | 'turn-up'
    | 'band'
    | 'pair';
  text: string;
  title: string;
}

type CounterBadgeSpec = {
  kind: 'stun' | 'shield' | 'level' | 'charge' | 'finality' | 'hone' | 'time' | 'age' | 'fade';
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
  time: {
    kind: 'time',
    label: 'Time',
    title: (n) => `Time counters: ${n}. Time travel can add or remove one.`,
  },
  age: {
    kind: 'age',
    label: 'Age',
    title: (n) => `Age counters: ${n}. The cumulative upkeep is paid once for each of them.`,
  },
  fade: {
    kind: 'fade',
    label: 'Fade',
    title: (n) => `Fade counters: ${n}. One goes away each upkeep, and then the permanent does.`,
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
  const chosenForGift =
    'optionalCostsPaid' in state && state.optionalCostsPaid.some((paid) => paid.keyword === 'gift');
  if ('chosenText' in state && state.chosenText && !chosenForGift) {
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
  if (state.attachedToPlayer !== null) {
    badges.push({
      kind: 'enchants',
      text: `On Seat ${(state.attachedToPlayer + 1).toString()}`,
      title: `This Aura enchants ${seatLabel(state.attachedToPlayer)}`,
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
  if ('band' in state && state.band !== null) {
    const name = `Band ${(state.band + 1).toString()}`;
    badges.push({
      kind: 'band',
      text: name,
      title: `${name}: what blocks one creature of the band blocks all of them`,
    });
  }
  if (state.paired !== null) {
    const name = `Pair ${(state.paired.number + 1).toString()}`;
    badges.push({
      kind: 'pair',
      text: name,
      title: `${name}: paired with the other creature of ${name} while both are creatures that their controller keeps`,
    });
  }
  if ('goadedBy' in state && state.goadedBy.length > 0) {
    const goaders = state.goadedBy.map(seatLabel).join(' and ');
    badges.push({
      kind: 'goaded',
      text: 'Goaded',
      title: `Goaded by ${goaders}: attacks each combat if able, and attacks a player other than ${goaders} if able`,
    });
  }
  if ('detained' in state && state.detained) {
    badges.push({
      kind: 'detained',
      text: 'Detained',
      title: "Cannot attack, block, or activate abilities until its detainer's next turn.",
    });
  }
  if ('monstrous' in state && state.monstrous) {
    badges.push({
      kind: 'monstrous',
      text: 'Monstrous',
      title: 'This permanent is monstrous and stays monstrous until it leaves the battlefield.',
    });
  }
  if ('saddled' in state && state.saddled) {
    badges.push({
      kind: 'saddled',
      text: 'Saddled',
      title: 'This permanent is saddled until end of turn.',
    });
  }
  if ('renowned' in state && state.renowned) {
    badges.push({
      kind: 'renowned',
      text: 'Renowned',
      title: 'This permanent is renowned and stays renowned until it leaves the battlefield.',
    });
  }
  if ('ringBearer' in state && state.ringBearer) {
    badges.push({
      kind: 'ring-bearer',
      text: 'Ring-bearer',
      title: 'Your Ring-bearer is legendary and gains the unlocked abilities of The Ring.',
    });
  }
  if ('suspected' in state && state.suspected) {
    badges.push({
      kind: 'suspected',
      text: 'Suspected',
      title: 'This creature has menace and cannot block.',
    });
  }
  if ('unearthed' in state && state.unearthed) {
    badges.push({
      kind: 'unearthed',
      text: 'Unearthed',
      title: 'Exiled at the next end step, or if it would leave the battlefield.',
    });
  }
  if ('harnessed' in state && state.harnessed) {
    badges.push({
      kind: 'harnessed',
      text: 'Harnessed',
      title: 'This permanent is harnessed.',
    });
  }
  if ('hauntedBy' in state && state.hauntedBy.length > 0) {
    const cards = state.hauntedBy.length;
    badges.push({
      kind: 'haunted',
      text: cards === 1 ? 'Haunted' : `Haunted x${cards.toString()}`,
      title: `${cards === 1 ? 'An exiled card haunts' : `${cards.toString()} exiled cards haunt`} this permanent and can trigger when it dies.`,
    });
  }
  if ('encodedBy' in state && state.encodedBy.length > 0) {
    const cards = state.encodedBy.length;
    badges.push({
      kind: 'encoded',
      text: cards === 1 ? 'Encoded' : `Encoded x${cards.toString()}`,
      title: `${cards === 1 ? 'An exiled card is' : `${cards.toString()} exiled cards are`} encoded on this permanent. Its controller may cast a free copy when it deals combat damage to a player.`,
    });
  }
  if (state.exertedBy.length > 0) {
    badges.push({
      kind: 'exerted',
      text: 'Exerted',
      title: `This permanent does not untap during ${state.exertedBy.map((seat) => `${seatLabel(seat)}'s`).join(' or ')} next untap step.`,
    });
  }
  if (state.faceDown && 'turnUpCosts' in state && state.turnUpCosts.length > 0) {
    const cost = state.turnUpCosts.map(turnUpCost).join(' or');
    badges.push({
      kind: 'turn-up',
      text: `Turn up${cost}`,
      title: `Click to turn this permanent face up${cost.startsWith(':') ? '' : ' for'}${cost}.`,
    });
  }
  if (state.regenerationShields > 0) {
    const shields = state.regenerationShields;
    badges.push({
      kind: 'regen',
      text: shields > 1 ? `Regen ${shields.toString()}` : 'Regen',
      title: `Regeneration shield${shields > 1 ? `s: ${shields.toString()}` : ''}. The next time this permanent would be destroyed this turn, it is tapped and its damage is removed instead, and it leaves combat.`,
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

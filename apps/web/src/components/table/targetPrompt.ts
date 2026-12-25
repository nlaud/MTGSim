import type { Cmp } from '../../generated/Cmp';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { Filter } from '../../generated/Filter';
import type { GroupId } from '../../generated/GroupId';
import type { TargetChoice } from '../../generated/TargetChoice';
import type { TargetFilter } from '../../generated/TargetFilter';
import type { TargetSpec } from '../../generated/TargetSpec';
import { formatValue } from './abilitySummary';
import { KEYWORD_NAMES } from './keywordNames';
import { sectorName } from './sectorName';

const seatLabel = (seat: number, names: readonly string[]) =>
  names[seat] ?? `Seat ${(seat + 1).toString()}`;

export function withArticle(text: string): string {
  if (text.startsWith('other ')) return `an${text}`;
  return /^[aeiou]/i.test(text) ? `an ${text}` : `a ${text}`;
}

const SKIPPED: TargetChoice = { kind: 'skipped' };

export const sameChoice = (a: TargetChoice, b: TargetChoice) =>
  a.kind === 'skipped' || b.kind === 'skipped'
    ? a.kind === b.kind
    : a.kind === b.kind && a.value === b.value;

interface FilterParts {
  nouns: string[];
  adjectives: string[];
  suffixes: string[];
}

type WordFilter = Extract<Filter, string>;

type PropertyComparison = Extract<Filter, { propertyCompare: unknown }>['propertyCompare'];

const FILTER_WORDS: Record<WordFilter, [keyof FilterParts, string]> = {
  selfRef: ['suffixes', 'this permanent'],
  attachedToSelf: ['suffixes', 'attached to this'],
  tapped: ['adjectives', 'tapped'],
  blocking: ['adjectives', 'blocking'],
  bandedWithSource: ['suffixes', 'banded with this creature'],
  pairedWithSource: ['suffixes', 'paired with this creature'],
  crewedSource: ['suffixes', 'that crewed this Vehicle this turn'],
  saddledSource: ['suffixes', 'that saddled this Mount this turn'],
  tougherThanPower: ['suffixes', 'with toughness greater than its power'],
  convokedSource: ['suffixes', 'that convoked this spell'],
  attacking: ['adjectives', 'attacking'],
  chosenColor: ['suffixes', 'of the chosen color'],
  inChosenSector: ['suffixes', 'in the chosen sector'],
  chosenName: ['suffixes', 'with the chosen name'],
  chosenType: ['suffixes', 'of the chosen type'],
  createdWithSource: ['suffixes', 'created with this'],
  unblocked: ['adjectives', 'unblocked'],
  hauntedBySource: ['suffixes', 'this card haunts'],
  assimilatedWithSource: ['suffixes', 'assimilated with this'],
  dealtDamageThisTurn: ['suffixes', 'that was dealt damage this turn'],
  activatedThisTurn: ['suffixes', 'whose activated ability was activated this turn'],
  triggeredAbility: ['adjectives', 'triggered'],
  activatedAbility: ['adjectives', 'activated'],
  stickered: ['adjectives', 'stickered'],
  modified: ['adjectives', 'modified'],
  historic: ['adjectives', 'historic'],
  worthy: ['adjectives', 'worthy'],
  faceDown: ['adjectives', 'face-down'],
  transformed: ['adjectives', 'transformed'],
  token: ['nouns', 'token'],
  commander: ['nouns', 'commander'],
  hasAdventure: ['suffixes', 'with an Adventure'],
  hasOmen: ['suffixes', 'with an Omen'],
  hasPrepareSpell: ['suffixes', 'with a prepare spell'],
  sameNameAsSelf: ['suffixes', 'with the same name as this'],
  differentNameThanSelf: ['suffixes', 'with a different name than this'],
  ringBearer: ['adjectives', 'Ring-bearer'],
  suspected: ['adjectives', 'suspected'],
  renowned: ['adjectives', 'renowned'],
  harnessed: ['adjectives', 'harnessed'],
  saddled: ['adjectives', 'saddled'],
  cantBeBeamedUp: ['suffixes', "that can't be beamed up"],
  kicked: ['adjectives', 'kicked'],
};

const PROPERTY_WORDS: Partial<Record<string, string>> = {
  power: 'power',
  toughness: 'toughness',
  manaValue: 'mana value',
  basePower: 'base power',
  baseToughness: 'base toughness',
};

const COMPARISON_WORDS: Record<Cmp, string> = {
  equal: '',
  lessOrEqual: ' or less',
  greaterOrEqual: ' or greater',
  less: 'less than ',
  greater: 'greater than ',
};

function oneOf(names: string[]): string {
  if (names.length < 3) return names.join(' or ');
  return `${names.slice(0, -1).join(', ')}, or ${names.slice(-1).join('')}`;
}

const OWN_COMPARISON_WORDS: Record<Cmp, string> = {
  equal: 'equal to',
  lessOrEqual: 'less than or equal to',
  greaterOrEqual: 'greater than or equal to',
  less: 'less than',
  greater: 'greater than',
};

function describeComparison({ prop, cmp, value }: PropertyComparison): string {
  const property = typeof prop === 'string' ? PROPERTY_WORDS[prop] : undefined;
  if (property === undefined) return 'with a matching value';
  if (typeof value === 'object' && 'property' in value && value.property.of === 'source') {
    const own = typeof value.property.prop === 'string' ? value.property.prop : '';
    return `with ${property} ${OWN_COMPARISON_WORDS[cmp]} this permanent's ${PROPERTY_WORDS[own] ?? 'value'}`;
  }
  const amount = formatValue(value);
  const words = COMPARISON_WORDS[cmp];
  return cmp === 'less' || cmp === 'greater'
    ? `with ${property} ${words}${amount}`
    : `with ${property} ${amount}${words}`;
}

function collect(filter: Filter, names: readonly string[], parts: FilterParts): void {
  if (typeof filter === 'string') {
    const [place, words] = FILTER_WORDS[filter];
    parts[place].push(words);
  } else if ('hasType' in filter) {
    parts.nouns.push(filter.hasType);
  } else if ('hasSupertype' in filter) {
    parts.adjectives.push(filter.hasSupertype);
  } else if ('hasSubtype' in filter) {
    parts.nouns.push(filter.hasSubtype);
  } else if ('color' in filter) {
    parts.adjectives.push(filter.color);
  } else if ('controller' in filter) {
    parts.suffixes.push(filter.controller === 'you' ? 'you control' : 'an opponent controls');
  } else if ('owner' in filter) {
    parts.suffixes.push(filter.owner === 'you' ? 'you own' : 'an opponent owns');
  } else if ('controlledByPlayer' in filter) {
    parts.suffixes.push(`controlled by ${seatLabel(filter.controlledByPlayer, names)}`);
  } else if ('controlledBy' in filter) {
    parts.suffixes.push(
      filter.controlledBy === 'enchanted' ? 'enchanted player controls' : 'that player controls',
    );
  } else if ('and' in filter) {
    for (const part of filter.and) collect(part, names, parts);
  } else if ('or' in filter) {
    const colors = filter.or.flatMap((f) =>
      typeof f === 'object' && 'color' in f ? [f.color] : [],
    );
    if (colors.length === filter.or.length) parts.adjectives.push(colors.join(' or '));
    else parts.nouns.push(oneOf(filter.or.map((f) => describeFilter(f, names))));
  } else if ('not' in filter && typeof filter.not !== 'string' && 'controller' in filter.not) {
    parts.suffixes.push(
      filter.not.controller === 'you' ? "you don't control" : "an opponent doesn't control",
    );
  } else if ('not' in filter && filter.not === 'selfRef') {
    parts.adjectives.unshift('other');
  } else if ('not' in filter) {
    parts.adjectives.push(`non-${describeFilter(filter.not, names)}`);
  } else if ('propertyCompare' in filter) {
    parts.suffixes.push(describeComparison(filter.propertyCompare));
  } else if ('hasKeyword' in filter) {
    parts.suffixes.push(`with ${KEYWORD_NAMES[filter.hasKeyword].toLowerCase()}`);
  } else if ('subtypeBatch' in filter) {
    parts.nouns.push(filter.subtypeBatch);
  } else if ('ownedByPlayer' in filter) {
    parts.suffixes.push(`owned by ${seatLabel(filter.ownedByPlayer, names)}`);
  } else if ('spellCast' in filter) {
    collect(filter.spellCast, names, parts);
  } else if ('named' in filter) {
    parts.suffixes.push(`named ${filter.named}`);
  } else if ('targetCount' in filter) {
    const count = filter.targetCount;
    parts.suffixes.push(count === 1 ? 'with one target' : `with ${count.toString()} targets`);
  } else if ('targetsOnly' in filter) {
    parts.suffixes.push(
      `that targets only ${withArticle(describeFilter(filter.targetsOnly, names))}`,
    );
  } else if ('inSector' in filter) {
    parts.suffixes.push(`in the ${sectorName(filter.inSector).toLowerCase()} sector`);
  } else {
    parts.suffixes.push(`that targets ${withArticle(describeFilter(filter.targets, names))}`);
  }
}

export function describeFilter(
  filter: Filter,
  names: readonly string[] = [],
  kind: 'permanent' | 'spell' | 'card' = 'permanent',
): string {
  const parts: FilterParts = { nouns: [], adjectives: [], suffixes: [] };
  collect(filter, names, parts);
  const last = (noun: string) => (noun === 'token' || noun === 'commander' ? 1 : 0);
  const nouns = [...parts.nouns].sort((a, b) => last(a) - last(b));
  if (nouns.length === 0 || kind !== 'permanent') nouns.push(kind);
  const named = parts.suffixes.some((s) => s.startsWith('controlled by '));
  const suffixes = named
    ? parts.suffixes.filter((s) => s !== 'an opponent controls')
    : parts.suffixes;
  return [...parts.adjectives, ...nouns, ...suffixes].join(' ');
}

export function describeTargetFilter(filter: TargetFilter, names: readonly string[] = []): string {
  if (filter === 'anyTarget') return 'any target';
  if (filter === 'player') return 'a player';
  if (filter === 'opponent') return 'an opponent';
  if ('permanent' in filter) return withArticle(describeFilter(filter.permanent, names));
  if ('cardInYourGraveyard' in filter) {
    return `${withArticle(describeFilter(filter.cardInYourGraveyard, names, 'card'))} in your graveyard`;
  }
  if ('spell' in filter) return withArticle(describeFilter(filter.spell, names, 'spell'));
  if ('ability' in filter) return 'an ability';
  if ('cardInAnyGraveyard' in filter) {
    return `${withArticle(describeFilter(filter.cardInAnyGraveyard, names, 'card'))} in a graveyard`;
  }
  return `each opponent: ${describeTargetFilter(filter.perOpponent, names)}`;
}

const otherThanEarlier = (article: string) => (article === 'any ' ? 'any other ' : 'another ');

export interface TargetPromptOptions {
  retargets?: string | null;
  keepable?: boolean;
  askedFor?: string | null;
  place?: number;
  total?: number;
}

export function targetPromptText(
  specs: readonly TargetSpec[],
  open: readonly number[],
  names: readonly string[] = [],
  {
    retargets = null,
    keepable = false,
    askedFor = null,
    place: position = (open[0] ?? specs.length) + 1,
    total = specs.length,
  }: TargetPromptOptions = {},
): string {
  const place = total > 1 ? ` (${position.toString()}/${total.toString()})` : '';
  const base = retargets === null ? 'Choose target' : `Choose a new target for ${retargets}`;
  const verb = askedFor ? `${base} for ${askedFor}` : base;
  const wanted = open.flatMap((index) => {
    const spec = specs[index];
    if (!spec) return [];
    const target = describeTargetFilter(spec.filter, names);
    return [spec.differsFrom ? target.replace(/^(an?|any) /, otherThanEarlier) : target];
  });
  if (wanted.length === 0) return `${verb}${place}`;
  const text = `${verb}${place}: ${[...new Set(wanted)].join(' or ')}`;
  return keepable ? `${text}. Choose the current target to keep it` : text;
}

type TargetRequest = Extract<DecisionRequest, { kind: 'chooseTargets' }>;

export const chosenCount = (chosen: readonly TargetChoice[]): number =>
  chosen.filter((choice) => choice.kind !== 'skipped').length;

export function targetRequestText(
  request: TargetRequest,
  open: readonly number[],
  chosen: readonly TargetChoice[],
  names: readonly string[],
): string {
  const next = open[0] ?? chosen.length;
  const current = request.current[next];
  const retargets = request.current.length > 0;
  const askable = request.targets.filter(
    (spec, slot) => !spec.upTo || (request.legalChoices[slot]?.length ?? 0) > 0,
  );
  return targetPromptText(request.targets, open, names, {
    retargets: retargets ? request.sourceName || 'the copy' : null,
    keepable:
      current !== undefined &&
      (request.legalChoices[next]?.some((c) => sameChoice(c, current)) ?? false),
    askedFor: request.askedFor === null ? null : seatLabel(request.askedFor, names),
    ...(retargets ? {} : { place: chosenCount(chosen) + 1, total: askable.length }),
  });
}

export function targetSlotGroups(specs: readonly TargetSpec[]): number[] {
  const groups: number[] = [];
  let group = 0;
  let index = 0;
  while (index < specs.length) {
    const size = Math.min(Math.max(specs[index]?.count ?? 1, 1), specs.length - index);
    for (let i = 0; i < size; i += 1) groups.push(group);
    index += size;
    group += 1;
  }
  return groups;
}

export type PileSize = (id: GroupId) => number;

const onePerPile: PileSize = () => 1;

export function slotChoices(
  specs: readonly TargetSpec[],
  legalChoices: readonly (readonly TargetChoice[])[],
  chosen: readonly TargetChoice[],
  index: number,
  pileSize: PileSize = onePerPile,
): TargetChoice[] {
  const groups = targetSlotGroups(specs);
  const earliest = index - (specs[index]?.differsFrom ?? 0);
  const taken = chosen.filter(
    (_, i) =>
      i !== index &&
      (groups[i] === groups[index] ||
        (i >= earliest && i < index) ||
        (i > index && i - (specs[i]?.differsFrom ?? 0) <= index)),
  );
  return (legalChoices[index] ?? []).filter((c) => {
    const times = taken.filter((t) => sameChoice(t, c)).length;
    return times < (c.kind === 'object' ? pileSize(c.value) : 1);
  });
}

export function keepSingleChoices(
  specs: readonly TargetSpec[],
  legalChoices: readonly (readonly TargetChoice[])[],
  current: readonly TargetChoice[],
  chosen: readonly TargetChoice[],
  pileSize: PileSize = onePerPile,
): TargetChoice[] {
  const out = [...chosen];
  if (current.length === 0) return out;
  while (out.length < specs.length) {
    const choices = slotChoices(specs, legalChoices, out, out.length, pileSize);
    const only = choices[0];
    if (choices.length !== 1 || only === undefined) break;
    out.push(only);
  }
  return out;
}

export function openSlots(
  { targets, legalChoices, current }: Pick<TargetRequest, 'targets' | 'legalChoices' | 'current'>,
  chosen: readonly TargetChoice[],
  closed = 0,
  pileSize: PileSize = onePerPile,
): number[] {
  if (current.length > 0) return chosen.length < targets.length ? [chosen.length] : [];
  const open: number[] = [];
  for (const [slot, spec] of targets.entries()) {
    if (slot < closed || (chosen[slot] ?? SKIPPED).kind !== 'skipped') continue;
    if (!spec.upTo) return [...open, slot];
    if (slotChoices(targets, legalChoices, chosen, slot, pileSize).length > 0) open.push(slot);
  }
  return open;
}

export function chooseForSlot(
  chosen: readonly TargetChoice[],
  slot: number,
  choice: TargetChoice,
): TargetChoice[] {
  const next = [...chosen];
  while (next.length < slot) next.push(SKIPPED);
  next[slot] = choice;
  return next;
}

export function allMandatoryChosen(
  specs: readonly TargetSpec[],
  chosen: readonly TargetChoice[],
): boolean {
  return specs.every(
    (spec, slot) => spec.upTo === true || (chosen[slot] ?? SKIPPED).kind !== 'skipped',
  );
}

export function endOfGroup(specs: readonly TargetSpec[], slot: number): number {
  const groups = targetSlotGroups(specs);
  return groups.lastIndexOf(groups[slot] ?? 0) + 1;
}

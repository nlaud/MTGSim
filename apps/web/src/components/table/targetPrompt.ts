import type { Filter } from '../../generated/Filter';
import type { GroupId } from '../../generated/GroupId';
import type { TargetChoice } from '../../generated/TargetChoice';
import type { TargetFilter } from '../../generated/TargetFilter';
import type { TargetSpec } from '../../generated/TargetSpec';

const seatLabel = (seat: number, names: readonly string[]) =>
  names[seat] ?? `Seat ${(seat + 1).toString()}`;

interface FilterParts {
  nouns: string[];
  adjectives: string[];
  suffixes: string[];
}

function collect(filter: Filter, names: readonly string[], parts: FilterParts): void {
  if (filter === 'selfRef') {
    parts.suffixes.push('this permanent');
  } else if (filter === 'attachedToSelf') {
    parts.suffixes.push('attached to this');
  } else if (filter === 'tapped') {
    parts.adjectives.push('tapped');
  } else if (filter === 'attacking') {
    parts.adjectives.push('attacking');
  } else if (filter === 'chosenColor') {
    parts.suffixes.push('of the chosen color');
  } else if (filter === 'createdWithSource') {
    parts.suffixes.push('created with this');
  } else if (filter === 'dealtDamageThisTurn') {
    parts.suffixes.push('that was dealt damage this turn');
  } else if (filter === 'triggeredAbility') {
    parts.adjectives.push('triggered');
  } else if (filter === 'stickered') {
    parts.adjectives.push('stickered');
  } else if (filter === 'activatedAbility') {
    parts.adjectives.push('activated');
  } else if (filter === 'sameNameAsSelf') {
    parts.suffixes.push('with the same name as this');
  } else if (filter === 'differentNameThanSelf') {
    parts.suffixes.push('with a different name than this');
  } else if (typeof filter === 'string') {
    if (filter === 'modified') parts.adjectives.push('modified');
    else if (filter === 'historic') parts.adjectives.push('historic');
    else if (filter === 'worthy') parts.adjectives.push('worthy');
    else parts.suffixes.push('whose activated ability was activated this turn');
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
  } else if ('controlledByPlayer' in filter) {
    parts.suffixes.push(`controlled by ${seatLabel(filter.controlledByPlayer, names)}`);
  } else if ('and' in filter) {
    for (const part of filter.and) collect(part, names, parts);
  } else if ('or' in filter) {
    parts.nouns.push(filter.or.map((f) => describeFilter(f, names)).join(' or '));
  } else if ('not' in filter) {
    parts.adjectives.push(`non-${describeFilter(filter.not, names)}`);
  } else if ('propertyCompare' in filter) {
    parts.suffixes.push('with a matching value');
  }
}

/** Says what a filter picks, such as "creature controlled by Seat 2". */
export function describeFilter(filter: Filter, names: readonly string[] = []): string {
  const parts: FilterParts = { nouns: [], adjectives: [], suffixes: [] };
  collect(filter, names, parts);
  const noun = parts.nouns.length > 0 ? parts.nouns.join(' ') : 'permanent';
  // A named player says more than "an opponent", so the second leaves.
  const named = parts.suffixes.some((s) => s.startsWith('controlled by '));
  const suffixes = named
    ? parts.suffixes.filter((s) => s !== 'an opponent controls')
    : parts.suffixes;
  return [...parts.adjectives, noun, ...suffixes].join(' ');
}

const withArticle = (text: string) => (/^[aeiou]/i.test(text) ? `an ${text}` : `a ${text}`);

/** Says what one target slot of a spell or ability can be. */
export function describeTargetFilter(filter: TargetFilter, names: readonly string[] = []): string {
  if (filter === 'anyTarget') return 'any target';
  if (filter === 'player') return 'a player';
  if (filter === 'opponent') return 'an opponent';
  if ('permanent' in filter) return withArticle(describeFilter(filter.permanent, names));
  if ('cardInYourGraveyard' in filter) {
    return `${withArticle(describeFilter(filter.cardInYourGraveyard, names))} card in your graveyard`;
  }
  if ('spell' in filter) return `${withArticle(describeFilter(filter.spell, names))} spell`;
  if ('ability' in filter) return 'an ability';
  if ('cardInAnyGraveyard' in filter) {
    return `${withArticle(describeFilter(filter.cardInAnyGraveyard, names))} card in a graveyard`;
  }
  return `each opponent: ${describeTargetFilter(filter.perOpponent, names)}`;
}

/**
 * The text that asks for target number `index` (counting from 0) of a list of target slots.
 * With `copy` set, the targets are the new targets of a copy, and the current one may stay.
 */
export function targetPromptText(
  specs: readonly TargetSpec[],
  index: number,
  names: readonly string[] = [],
  copy = false,
  askedFor: string | null = null,
): string {
  const spec = specs[index];
  const place = specs.length > 1 ? ` (${(index + 1).toString()}/${specs.length.toString()})` : '';
  const base = copy ? 'Choose a new target for the copy' : 'Choose target';
  // An opponent picks some targets of a spell or ability (rules 601.7 and 602.3).
  const verb = askedFor ? `${base} for ${askedFor}` : base;
  if (!spec) return `${verb}${place}`;
  const text = `${verb}${place}: ${describeTargetFilter(spec.filter, names)}`;
  return copy ? `${text}. Choose the current target to keep it` : text;
}

/**
 * The number of the use of the word "target" that each slot answers. A spell that asks for
 * "two target creatures" gives two slots that carry a count of 2, and they answer one use
 * together (rule 601.2c).
 */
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

const sameChoice = (a: TargetChoice, b: TargetChoice) => a.kind === b.kind && a.value === b.value;

/** How many objects a pile holds. A pile the table does not know counts as one object. */
export type PileSize = (id: GroupId) => number;

const onePerPile: PileSize = () => 1;

/**
 * What the player may choose for slot `index` once the earlier slots hold `chosen`: the legal
 * choices of the slot, without what other slots of the same use of the word "target" already
 * hold (rule 601.2c). A pile of equal objects holds that many objects, so one use of the word
 * may choose it once for each object in it. A different use of the word may choose the same
 * object again.
 */
export function slotChoices(
  specs: readonly TargetSpec[],
  legalChoices: readonly (readonly TargetChoice[])[],
  chosen: readonly TargetChoice[],
  index: number,
  pileSize: PileSize = onePerPile,
): TargetChoice[] {
  const groups = targetSlotGroups(specs);
  const taken = chosen.filter((_, i) => groups[i] === groups[index]);
  return (legalChoices[index] ?? []).filter((c) => {
    const times = taken.filter((t) => sameChoice(t, c)).length;
    return times < (c.kind === 'object' ? pileSize(c.value) : 1);
  });
}

/**
 * Adds to `chosen` every following slot of a copy's new targets that has only one choice. The
 * copy keeps its current target there (rule 707.10c), so the player is not asked about it.
 * Other questions about targets are asked slot by slot.
 */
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

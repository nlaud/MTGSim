import type { Filter } from '../../generated/Filter';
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
  } else if (filter === 'dealtDamageThisTurn') {
    parts.suffixes.push('that was dealt damage this turn');
  } else if (filter === 'triggeredAbility') {
    parts.adjectives.push('triggered');
  } else if (filter === 'activatedAbility') {
    parts.adjectives.push('activated');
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
  return `each opponent: ${describeTargetFilter(filter.perOpponent, names)}`;
}

/** The text that asks for target number `index` (counting from 0) of a list of target slots. */
export function targetPromptText(
  specs: readonly TargetSpec[],
  index: number,
  names: readonly string[] = [],
): string {
  const spec = specs[index];
  const place = specs.length > 1 ? ` (${(index + 1).toString()}/${specs.length.toString()})` : '';
  if (!spec) return `Choose target${place}`;
  return `Choose target${place}: ${describeTargetFilter(spec.filter, names)}`;
}

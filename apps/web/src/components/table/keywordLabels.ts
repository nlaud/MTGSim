import type { Ability } from '../../generated/Ability';
import type { Color } from '../../generated/Color';
import type { Filter } from '../../generated/Filter';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import type { KeywordAbility } from '../../generated/KeywordAbility';
import type { KeywordId } from '../../generated/KeywordId';
import type { KeywordQuality } from '../../generated/KeywordQuality';
import { formatQty } from '../cardStackUtils';
import { costAction, describeCost } from './describeCost';
import { KEYWORD_NAMES } from './keywordNames';
import { describeFilter } from './targetPrompt';

export interface KeywordMark {
  kind: KeywordId;
  labels: string[];
  colors: Color[];
  counters: string | null;
}

const NOT_ON_THE_TILE: ReadonlySet<KeywordId> = new Set([
  'amplify',
  'buyback',
  'cycling',
  'flashback',
  'kicker',
  'madness',
  'multikicker',
  'stickerKicker',
  'crew',
  'saddle',
  'station',
  'exhaust',
  'powerUp',
  'offspring',
  'jobSelect',
  'partner',
  'chooseABackground',
  'doctorsCompanion',
  'assist',
  'foretell',
  'mutate',
  'bloodthirst',
  'sunburst',
  'splice',
  'storm',
  'affinity',
  'entwine',
  'offering',
  'replicate',
  'forecast',
  'delve',
  'transfigure',
  'reinforce',
  'conspire',
  'retrace',
  'cascade',
  'rebound',
  'miracle',
  'overload',
  'devour',
  'unearth',
  'scavenge',
  'levelUp',
  'livingWeapon',
  'evoke',
  'prowl',
  'bestow',
  'cipher',
  'dash',
  'awaken',
  'surge',
  'emerge',
  'disturb',
  'cleave',
  'compleated',
  'reconfigure',
  'blitz',
  'casualty',
  'ravenous',
  'squad',
  'moreThanMeetsTheEye',
  'forMirrodin',
  'backup',
  'bargain',
  'craft',
  'disguise',
  'plot',
  'escalate',
  'tribute',
  'outlast',
  'exploit',
  'devoid',
  'convoke',
  'fabricate',
  'undaunted',
  'improvise',
  'riot',
  'spectacle',
  'boast',
  'demonstrate',
  'aftermath',
  'embalm',
  'eternalize',
  'jumpStart',
  'escape',
  'encore',
  'morph',
  'megamorph',
  'ninjutsu',
  'commanderNinjutsu',
  'epic',
  'dredge',
  'transmute',
  'haunt',
  'recover',
  'splitSecond',
  'ripple',
  'suspend',
  'auraSwap',
  'champion',
  'hideaway',
  'gravestorm',
  'enchant',
  'equip',
  'fortify',
  'flash',
  'fuse',
  'readAhead',
  'entersPrepared',
  'spaceSculptor',
  'startYourEngines',
  'freerunning',
  'impending',
  'harmonize',
  'warp',
  'mayhem',
  'webSlinging',
  'sneak',
  'beamMeUp',
  'gift',
  'paradigm',
  'teamwork',
]);

const PLURAL_TYPES: Partial<Record<string, string>> = {
  sorcery: 'sorceries',
  Dwarf: 'Dwarves',
  Elf: 'Elves',
  Werewolf: 'Werewolves',
  Wolf: 'Wolves',
};

const plural = (noun: string) => PLURAL_TYPES[noun] ?? `${noun}s`;

function colorCount(filter: Filter): string | null {
  if (typeof filter !== 'object' || !('propertyCompare' in filter)) return null;
  const { prop, cmp, value } = filter.propertyCompare;
  const amount = typeof value === 'object' && 'fixed' in value ? value.fixed : null;
  if (amount === null) return null;
  if (prop === 'colors') {
    if (amount === '0') return 'colorless';
    if (amount === '1' && cmp === 'equal') return 'monocolored';
    return 'multicolored';
  }
  if (prop === 'manaValue') {
    const bound = { equal: '', lessOrEqual: ' or less', greaterOrEqual: ' or greater' };
    return cmp in bound
      ? `mana value ${formatQty(amount)}${bound[cmp as keyof typeof bound]}`
      : null;
  }
  return null;
}

function describeQualityFilter(filter: Filter): string {
  if (typeof filter === 'object') {
    if ('color' in filter) return filter.color;
    if ('hasType' in filter) return plural(filter.hasType);
    if ('hasSubtype' in filter) return plural(filter.hasSubtype);
    if ('or' in filter) return filter.or.map(describeQualityFilter).join(' and from ');
    const counted = colorCount(filter);
    if (counted) return counted;
  }
  return describeFilter(filter)
    .replace(/ permanent\b/, '')
    .replace(/\bcreature$/, 'creatures');
}

function describeQuality(quality: KeywordQuality): string {
  if (quality === 'everything') return 'everything';
  if (quality === 'anyPlayer') return 'each player';
  if (quality === 'opponents') return 'your opponents';
  if (quality === 'eachColor') return 'each color';
  if (quality === 'eachOfItsColors') return 'each of its colors';
  if ('player' in quality) return 'the chosen player';
  return describeQualityFilter(quality.filter);
}

function landwalkName(quality: KeywordQuality | null): string {
  if (quality === null || typeof quality !== 'object' || !('filter' in quality)) return 'Landwalk';
  const filter = quality.filter;
  const parts = typeof filter === 'object' && 'and' in filter ? filter.and : [filter];
  let land = ' landwalk';
  const words: string[] = [];
  for (const part of parts) {
    if (typeof part !== 'object') continue;
    if ('hasSubtype' in part) land = ` ${part.hasSubtype.toLowerCase()}walk`;
    else if ('hasSupertype' in part) words.push(part.hasSupertype);
    else if ('hasType' in part && part.hasType !== 'land') words.push(part.hasType);
    else if ('not' in part) words.push('nonbasic');
  }
  const text = `${words.join(' ')}${land}`.trim();
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export function keywordLabel(keyword: KeywordAbility): string {
  const name = KEYWORD_NAMES[keyword.kind];
  if (keyword.kind === 'landwalk') return landwalkName(keyword.quality);
  if (keyword.kind === 'bandsWithOther' && keyword.quality !== null) {
    return `${name} ${describeQuality(keyword.quality)}`;
  }
  if (keyword.quality !== null) return `${name} from ${describeQuality(keyword.quality)}`;
  if (keyword.cost.length === 0) {
    const value = keyword.value;
    return typeof value === 'object' && value !== null && 'fixed' in value
      ? `${name} ${formatQty(value.fixed)}`
      : name;
  }
  const onlyMana = keyword.cost.every(
    (cost) => typeof cost === 'object' && ('mana' in cost || 'genericMana' in cost),
  );
  return onlyMana
    ? `${name} ${describeCost(keyword.cost)}`
    : `${name} - ${costAction(keyword.cost)}`;
}

function colorsOf(quality: KeywordQuality | null): Color[] {
  if (quality === null || typeof quality !== 'object' || !('filter' in quality)) return [];
  const filter = quality.filter;
  const parts = typeof filter === 'object' && 'or' in filter ? filter.or : [filter];
  return parts.flatMap((part) => (typeof part === 'object' && 'color' in part ? [part.color] : []));
}

const KIND_OF_NAME = new Map(
  (Object.entries(KEYWORD_NAMES) as [KeywordId, string][]).map(([kind, name]) => [
    name.toLowerCase(),
    kind,
  ]),
);

export function keywordMarks(group: GroupView | Group): KeywordMark[] {
  const { state } = group;
  const marks = new Map<KeywordId, KeywordMark>();
  const add = (kind: KeywordId, label: string, colors: Color[] = []) => {
    if (NOT_ON_THE_TILE.has(kind)) return;
    const mark = marks.get(kind) ?? { kind, labels: [], colors: [], counters: null };
    if (!mark.labels.includes(label)) mark.labels.push(label);
    for (const color of colors) if (!mark.colors.includes(color)) mark.colors.push(color);
    marks.set(kind, mark);
  };
  const keywords = 'effectiveKeywords' in state ? state.effectiveKeywords : [];
  for (const kind of keywords) add(kind, KEYWORD_NAMES[kind]);
  const abilities: Ability[] = 'abilities' in state ? state.abilities : [];
  for (const ability of abilities) {
    if (!('keywordWith' in ability)) continue;
    const keyword = ability.keywordWith;
    add(keyword.kind, keywordLabel(keyword), colorsOf(keyword.quality));
  }
  if ('faceDownWard' in state && state.faceDownWard) add('ward', 'Ward {2}');
  for (const [counter, count] of Object.entries(state.counters)) {
    if (count === undefined || !counter.startsWith('keyword:')) continue;
    const kind = KIND_OF_NAME.get(counter.slice('keyword:'.length).toLowerCase());
    if (kind === undefined) continue;
    if (!marks.has(kind)) add(kind, KEYWORD_NAMES[kind]);
    const mark = marks.get(kind);
    if (mark) mark.counters = formatQty(count);
  }
  return [...marks.values()];
}

export function markTitle(mark: KeywordMark): string {
  const [first = '', ...rest] = mark.labels;
  const labels = [first, ...rest.map((label) => label.charAt(0).toLowerCase() + label.slice(1))];
  const text = labels.join(', ');
  if (mark.counters === null) return text;
  const name = KEYWORD_NAMES[mark.kind].toLowerCase();
  return `${text} (${mark.counters} ${name} ${mark.counters === '1' ? 'counter' : 'counters'})`;
}

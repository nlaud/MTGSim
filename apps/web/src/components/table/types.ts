import type { CardDetail } from '../../generated/CardDetail';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { Qty } from '../../generated/Qty';
import type { TokenDef } from '../../generated/TokenDef';
import type { LayerTraceStep } from '../../generated/LayerTraceStep';
import type { Color } from '../../generated/Color';
import type { ArtSource } from '../../generated/ArtSource';
import type { CardType } from '../../generated/CardType';
import type { DungeonView } from '../../generated/DungeonView';
import type { DungeonArt } from './dungeonArt';
import { cardImageUrl } from '../../api';
import { formatQty } from '../cardStackUtils';
import { costAction, describeCost } from './describeCost';
import { keywordLabel } from './keywordLabels';
import { hasTypeNow } from './typesInPlay';

export type PointOfView = number | 'sandbox';

export interface CardInfo {
  name: string;
  isCreature: boolean;
  isLand: boolean;
  powerToughness: string | null;
  printingId: string | null;
  vigilance: boolean;
  damage: number;
  faceIndex?: number;
  twoSided?: boolean;
  printedName?: string;
  tokenChanges?: string[];
}

export const TWO_SIDED_LAYOUTS: ReadonlySet<string> = new Set([
  'transform',
  'modal_dfc',
  'reversible_card',
]);

export function zoomUrls(info: CardInfo): string[] {
  if (!info.printingId) return [];
  const face = info.faceIndex ?? 0;
  const urls = [cardImageUrl(info.printingId, face, 'display')];
  if (info.twoSided) urls.push(cardImageUrl(info.printingId, face === 0 ? 1 : 0, 'display'));
  return urls;
}

function currentPowerToughness(
  power: string | null | undefined,
  toughness: string | null | undefined,
  state: GroupView['state'] | Group['state'],
  isCreature: boolean,
): string | null {
  const printed = Boolean(power) && Boolean(toughness);
  if (!printed && !isCreature) return null;
  if (
    'effectivePower' in state &&
    state.effectivePower !== null &&
    'effectiveToughness' in state &&
    state.effectiveToughness !== null
  ) {
    return `${state.effectivePower.toString()}/${state.effectiveToughness.toString()}`;
  }
  if (!printed) return null;
  const p = Number(power);
  const t = Number(toughness);
  if (!Number.isInteger(p) || !Number.isInteger(t)) {
    return `${power ?? ''}/${toughness ?? ''}`;
  }
  const plus = Number(state.counters.p1P1 ?? '0');
  const minus = Number(state.counters.m1M1 ?? '0');
  const bonus = plus - minus;
  return `${(p + bonus).toString()}/${(t + bonus).toString()}`;
}

export function turnOrderLabel(seat: number, firstSeat: number, playerCount: number): string {
  const place = ((seat - firstSeat + playerCount) % playerCount) + 1;
  const suffix = place === 1 ? 'st' : place === 2 ? 'nd' : place === 3 ? 'rd' : 'th';
  const ordinal = `${place.toString()}${suffix}`;
  if (playerCount !== 2) return ordinal;
  return place === 1 ? `${ordinal}, on the play` : `${ordinal}, on the draw`;
}

export interface PendingPart {
  key: string;
  qty: Qty;
  role: 'attack' | 'block' | 'blocked';
  bandChip?: BandChip | undefined;
}

export interface BandChip {
  text: string;
  title: string;
  isOpen: boolean;
  onPress?: (() => void) | undefined;
}

export function tokenArtKey(token: TokenDef): string {
  return JSON.stringify(token);
}

export function artForSource(
  source: ArtSource,
  cardCache: Record<string, CardDetail>,
  tokenArt: Record<string, string | null>,
): { printingId: string | null; faceIndex: number } {
  if (source.kind === 'card') {
    return {
      printingId: cardCache[source.value.oracleId]?.defaultPrintingId ?? null,
      faceIndex: source.value.face,
    };
  }
  return { printingId: tokenArt[tokenArtKey(source.value)] ?? null, faceIndex: 0 };
}

export function copiedArtSource(group: GroupView | Group): ArtSource | null {
  const state = group.state;
  if (state.artSource) {
    return state.artSource;
  }
  if (state.kind?.kind === 'token' && state.kind.value.copyArt) {
    return state.kind.value.copyArt;
  }
  return null;
}

function copiedName(source: ArtSource, cardCache: Record<string, CardDetail>): string | null {
  if (source.kind === 'token') return source.value.name;
  const detail = cardCache[source.value.oracleId];
  if (!detail) return null;
  const face = detail.faces.length > 1 ? detail.faces[source.value.face] : undefined;
  return face ? face.name : detail.name;
}

const COLOR_LETTERS: Record<Color, string> = {
  white: 'W',
  blue: 'U',
  black: 'B',
  red: 'R',
  green: 'G',
};

function changesFromCard(
  token: TokenDef,
  source: ArtSource | null,
  cardCache: Record<string, CardDetail>,
): string[] {
  if (source?.kind !== 'card') return [];
  const detail = cardCache[source.value.oracleId];
  if (!detail) return [];
  const card = detail.faces.length > 1 ? (detail.faces[source.value.face] ?? detail) : detail;
  const changes: string[] = [];
  const printed =
    'colors' in card
      ? card.colors
      : Object.values(COLOR_LETTERS).filter((letter) => card.manaCost.includes(letter));
  const printedColors = [...printed].sort().join('');
  const colors = token.colors
    .map((color) => COLOR_LETTERS[color])
    .sort()
    .join('');
  if (colors !== printedColors) {
    changes.push(`Is now ${token.colors.length > 0 ? token.colors.join(' and ') : 'colorless'}`);
  }
  const printedTypes = card.typeLine.toLowerCase().split(' ');
  if (token.subtypes.some((subtype) => !printedTypes.includes(subtype.toLowerCase()))) {
    changes.push(`Is now: ${typeLine(token)}`);
  }
  if (
    token.power !== null &&
    token.toughness !== null &&
    (token.power.toString() !== card.power || token.toughness.toString() !== card.toughness) &&
    /^\d+$/.test(card.power ?? '')
  ) {
    changes.push(`Is now ${token.power.toString()}/${token.toughness.toString()}`);
  }
  return changes;
}

export function getGroupCardInfo(
  group: GroupView | Group,
  cardCache: Record<string, CardDetail>,
  tokenArt: Record<string, string | null> = {},
): CardInfo {
  const kind = group.state.kind;
  const copied = kind ? copiedArtSource(group) : null;
  const copiedArt = copied ? artForSource(copied, cardCache, tokenArt) : null;
  const effectiveKeywords = 'effectiveKeywords' in group.state ? group.state.effectiveKeywords : [];
  const granted = effectiveKeywords.includes('vigilance');
  const currentName = 'currentName' in group.state ? group.state.currentName : null;
  if (!kind) {
    const power = 'effectivePower' in group.state ? group.state.effectivePower : null;
    const toughness = 'effectiveToughness' in group.state ? group.state.effectiveToughness : null;
    return {
      name: 'Face-down card',
      isCreature: group.state.faceDown,
      isLand: false,
      powerToughness:
        power !== null && toughness !== null ? `${power.toString()}/${toughness.toString()}` : null,
      printingId: null,
      vigilance: false,
      damage: group.state.markedDamage,
    };
  }

  if (kind.kind === 'token') {
    const token = kind.value;
    const isCreature = hasTypeNow(group, 'creature', token.cardTypes);
    const isLand = hasTypeNow(group, 'land', token.cardTypes);
    const pt = currentPowerToughness(
      token.power?.toString(),
      token.toughness?.toString(),
      group.state,
      isCreature,
    );
    return {
      name: currentName ?? token.name,
      isCreature,
      isLand,
      powerToughness: pt,
      printingId: copiedArt ? copiedArt.printingId : (tokenArt[tokenArtKey(token)] ?? null),
      vigilance: token.keywords.includes('vigilance') || granted,
      damage: group.state.markedDamage,
      faceIndex: copiedArt ? copiedArt.faceIndex : 0,
      tokenChanges: changesFromCard(token, copied, cardCache),
    };
  }

  if (kind.kind === 'ability') {
    const ab = kind.value;
    const sourceName =
      currentName ?? (ab.sourceCardId ? cardCache[ab.sourceCardId]?.name : undefined);
    const kindName = ab.kind === 'activated' ? 'Activated ability' : 'Triggered ability';
    return {
      name: sourceName ? `${sourceName} ability` : kindName,
      isCreature: false,
      isLand: false,
      powerToughness: null,
      printingId: copiedArt
        ? copiedArt.printingId
        : ab.sourceCardId
          ? (cardCache[ab.sourceCardId]?.defaultPrintingId ?? null)
          : null,
      vigilance: false,
      damage: 0,
      faceIndex: copiedArt ? copiedArt.faceIndex : 0,
    };
  }

  const oracleId = kind.value;
  const detail = cardCache[oracleId];
  if (!detail) {
    return {
      name: oracleId,
      isCreature: false,
      isLand: false,
      powerToughness: null,
      printingId: null,
      vigilance: false,
      damage: group.state.markedDamage,
      faceIndex: 0,
    };
  }

  const faceIndex = 'currentFace' in group.state ? group.state.currentFace : 0;
  const face = detail.faces.length > 1 ? detail.faces[faceIndex] : undefined;

  const doors = 'doors' in group.state ? group.state.doors : [];
  const fused = 'isFused' in group.state && group.state.isFused;
  const roomName = doors
    .filter((door) => door.unlocked)
    .map((door) => door.name)
    .join(' // ');
  const name =
    currentName ??
    (copied ? copiedName(copied, cardCache) : null) ??
    (roomName || (face && !fused ? face.name : detail.name));
  const typeLine = face ? face.typeLine : detail.typeLine;
  const printed: CardType[] = [
    ...(typeLine.includes('Creature') ? (['creature'] as const) : []),
    ...(typeLine.includes('Land') ? (['land'] as const) : []),
  ];
  const isCreature = hasTypeNow(group, 'creature', printed);
  const isLand = hasTypeNow(group, 'land', printed);
  const power = face ? face.power : detail.power;
  const toughness = face ? face.toughness : detail.toughness;
  const pt = currentPowerToughness(power, toughness, group.state, isCreature);

  return {
    name,
    isCreature,
    isLand,
    powerToughness: pt,
    printingId: copiedArt ? copiedArt.printingId : detail.defaultPrintingId,
    vigilance: detail.keywords.some((k) => k.toLowerCase() === 'vigilance') || granted,
    damage: group.state.markedDamage,
    faceIndex: copiedArt ? copiedArt.faceIndex : faceIndex,
    twoSided: !copiedArt && detail.faces.length > 1 && TWO_SIDED_LAYOUTS.has(detail.layout),
    printedName: detail.name,
  };
}

export interface ZoomState {
  srcs: string[];
  notes: string[];
  targetRect: DOMRect | null;
  seat: number;
  pinned: boolean;
  permanent?: GroupView | Group | undefined;
  fromHand?: boolean | undefined;
  dungeon?: DungeonZoom | undefined;
}

export interface DungeonZoom {
  view: DungeonView;
  texts: (string | null)[];
  art: DungeonArt | null;
}

export type CardZoomHandler = (
  displayUrls: string[],
  targetRect: DOMRect | null,
  notes?: string[],
) => void;

export type DungeonZoomHandler = (dungeon: DungeonZoom, targetRect: DOMRect) => void;

export type CardPinHandler = (
  displayUrls: string[],
  targetRect: DOMRect | null,
  notes?: string[],
  permanent?: GroupView | Group,
) => void;

const signed = (n: number) => (n >= 0 ? `+${n.toString()}` : n.toString());

export function durationPhrase(step: LayerTraceStep): string {
  switch (step.duration) {
    case 'untilEndOfTurn':
      return 'until end of turn';
    case 'untilYourNextTurn':
      return 'until your next turn';
    case 'whileSourceOnBattlefield':
    case 'untilSourceLeaves':
      return step.sourceName ? `from ${step.sourceName}` : 'from a permanent';
    case 'indefinite':
      return 'for the rest of the game';
    default:
      return '';
  }
}

function capitalized(word: string): string {
  return word.charAt(0).toUpperCase() + word.slice(1);
}

function typeLine({
  supertypes,
  cardTypes,
  subtypes,
}: Pick<TokenDef, 'supertypes' | 'cardTypes' | 'subtypes'>): string {
  const creatureLast = [...cardTypes].sort(
    (a, b) => Number(a === 'creature') - Number(b === 'creature'),
  );
  const types = [...supertypes, ...creatureLast].map(capitalized).join(' ');
  return subtypes.length > 0 ? `${types} - ${subtypes.join(' ')}` : types;
}

const POWER_TOUGHNESS = /^(-?\d+)\/(-?\d+)$/;

export function activeEffects(group: GroupView | Group, info: CardInfo): string[] {
  const s = group.state;
  const notes: string[] = [];
  if (s.faceDown && 'turnUpCosts' in s && s.turnUpCosts.length > 0) {
    const costs = s.turnUpCosts.map((cost) => describeCost(cost) || costAction(cost));
    notes.push(`Turns face up for ${costs.join(' or ')}`);
  }
  notes.push(...(info.tokenChanges ?? []));
  const trace: LayerTraceStep[] = 'trace' in s && Array.isArray(s.trace) ? s.trace : [];
  let before: [number, number] | null = null;
  for (const step of trace) {
    const isEffect = step.duration !== null && step.characteristic !== 'base';
    const isCopy = isEffect && step.layer === 'copy';
    if (isCopy && !notes.includes(`Copy of ${info.name}`)) notes.push(`Copy of ${info.name}`);
    const match = POWER_TOUGHNESS.exec(step.valueAfter);
    if (match?.[1] !== undefined && match[2] !== undefined) {
      const after: [number, number] = [Number(match[1]), Number(match[2])];
      if (isEffect && !isCopy && before && (after[0] !== before[0] || after[1] !== before[1])) {
        const change = `${signed(after[0] - before[0])}/${signed(after[1] - before[1])}`;
        notes.push(`${change} ${durationPhrase(step)}`.trim());
      }
      before = after;
    }
    if (isCopy) continue;
    for (const keyword of step.grantedKeywords) {
      notes.push(`${keywordLabel(keyword)} ${durationPhrase(step)}`.trim());
    }
  }
  if ('cardTypes' in s && trace.some((step) => step.layer === 'type' && step.duration !== null)) {
    notes.push(`Is now: ${typeLine(s)}`);
  }
  if ('suspected' in s && s.suspected) {
    notes.push('Suspected: has menace and cannot block');
  }
  const plus = s.counters.p1P1;
  if (plus !== undefined && plus !== '0') {
    notes.push(`${formatQty(plus)} +1/+1 ${plus === '1' ? 'counter' : 'counters'}`);
  }
  const minus = s.counters.m1M1;
  if (minus !== undefined && minus !== '0') {
    notes.push(`${formatQty(minus)} -1/-1 ${minus === '1' ? 'counter' : 'counters'}`);
  }
  if (s.markedDamage > 0) {
    notes.push(`${s.markedDamage.toString()} damage marked`);
  }
  if ('attractionLights' in s && s.attractionLights.length > 0) {
    notes.push(`Lit numbers: ${s.attractionLights.join(', ')}`);
  }
  if (info.isCreature && s.summoningSick && !info.vigilance) {
    notes.push('Summoning sick');
  }
  return notes;
}

export interface MovePopoverState {
  groupId: GroupId;
  fromZone: { kind: string; seat?: number };
  maxQty: Qty;
  cardName: string;
  anchorRect?: DOMRect | null;
}

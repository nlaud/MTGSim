import type { CardDetail } from '../../generated/CardDetail';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { Qty } from '../../generated/Qty';
import type { KeywordId } from '../../generated/KeywordId';
import type { TokenDef } from '../../generated/TokenDef';
import type { LayerTraceStep } from '../../generated/LayerTraceStep';
import type { ArtSource } from '../../generated/ArtSource';
import type { CardType } from '../../generated/CardType';
import type { DungeonView } from '../../generated/DungeonView';
import type { DungeonArt } from './dungeonArt';
import { cardImageUrl } from '../../api';
import { formatQty } from '../cardStackUtils';
import { formatManaCost } from './manaCost';
import { hasTypeNow } from './typesInPlay';

export type PointOfView = number | 'sandbox';

export interface CardInfo {
  name: string;
  isCreature: boolean;
  isLand: boolean;
  powerToughness: string | null;
  printingId: string | null;
  /** Printed or granted vigilance: the creature does not tap to attack (rule 702.20). */
  vigilance: boolean;
  /** Damage marked on the object this turn (rule 120.3). */
  damage: number;
  faceIndex?: number;
  /** A card printed on two faces, each with its own image: a transforming or modal double-faced card. */
  twoSided?: boolean;
  /** The name printed on the card, with the names of all its faces, such as both halves of a split card. */
  printedName?: string;
}

/** Layouts with one image per face. Split, adventure and flip cards print on one image. */
export const TWO_SIDED_LAYOUTS: ReadonlySet<string> = new Set([
  'transform',
  'modal_dfc',
  'reversible_card',
]);

/**
 * The images a zoom shows for a card: the face that is up first, then the other face of a
 * two-sided card. Empty when the card has no art.
 */
export function zoomUrls(info: CardInfo): string[] {
  if (!info.printingId) return [];
  const face = info.faceIndex ?? 0;
  const urls = [cardImageUrl(info.printingId, face, 'display')];
  if (info.twoSided) urls.push(cardImageUrl(info.printingId, face === 0 ? 1 : 0, 'display'));
  return urls;
}

/**
 * Power and toughness as they stand now: the printed numbers plus "until end of turn" changes
 * and +1/+1 and -1/-1 counters. A printed value that is not a number (such as *) is shown as is.
 */
function currentPowerToughness(
  power: string,
  toughness: string,
  state: GroupView['state'] | Group['state'],
): string {
  if (
    'effectivePower' in state &&
    state.effectivePower !== null &&
    'effectiveToughness' in state &&
    state.effectiveToughness !== null
  ) {
    return `${state.effectivePower.toString()}/${state.effectiveToughness.toString()}`;
  }
  const p = Number(power);
  const t = Number(toughness);
  if (!Number.isInteger(p) || !Number.isInteger(t)) {
    return `${power}/${toughness}`;
  }
  const plus = Number(state.counters.p1P1 ?? '0');
  const minus = Number(state.counters.m1M1 ?? '0');
  const bonus = plus - minus;
  return `${(p + bonus).toString()}/${(t + bonus).toString()}`;
}

/**
 * Where a seat plays in turn order, counted from the seat that takes the first turn.
 * With two players it also says whether the seat is on the play or on the draw.
 */
export function turnOrderLabel(seat: number, firstSeat: number, playerCount: number): string {
  const place = ((seat - firstSeat + playerCount) % playerCount) + 1;
  const suffix = place === 1 ? 'st' : place === 2 ? 'nd' : place === 3 ? 'rd' : 'th';
  const ordinal = `${place.toString()}${suffix}`;
  if (playerCount !== 2) return ordinal;
  return place === 1 ? `${ordinal}, on the play` : `${ordinal}, on the draw`;
}

/**
 * The part of a pile that the deciding player has picked to attack or block, before the
 * declaration goes to the game. The table shows that part as a tile of its own.
 */
export interface PendingPart {
  /** Tells the parts of one pile apart. */
  key: string;
  qty: Qty;
  /** Attacks, blocks, or is an attacker that a block takes from its pile. */
  role: 'attack' | 'block' | 'blocked';
}

/** The key of a token definition in the token art cache. */
export function tokenArtKey(token: TokenDef): string {
  return JSON.stringify(token);
}

/**
 * The printing and face whose art shows for a copy of another object, or null when that art is
 * not known yet. A copy never falls back to its own art: that would show the wrong card.
 */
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

/** The art source of a group that copies another object, if it does. */
export function copiedArtSource(group: GroupView | Group): ArtSource | null {
  const state = group.state;
  // A view names the art of a copy effect, but says nothing (null) for a token that was made as
  // a copy: that token carries the art it was made to show.
  if (state.artSource) {
    return state.artSource;
  }
  if (state.kind?.kind === 'token' && state.kind.value.copyArt) {
    return state.kind.value.copyArt;
  }
  return null;
}

/** The name of the object a copy copies, or null when that card is not loaded yet. */
function copiedName(source: ArtSource, cardCache: Record<string, CardDetail>): string | null {
  if (source.kind === 'token') return source.value.name;
  const detail = cardCache[source.value.oracleId];
  if (!detail) return null;
  const face = detail.faces.length > 1 ? detail.faces[source.value.face] : undefined;
  return face ? face.name : detail.name;
}

/**
 * Extracts display information and classification from a group's state and the card catalog cache.
 * `tokenArt` maps a token definition (by `tokenArtKey`) to the printing whose art shows it.
 */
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
    // A face-down permanent another player controls is a plain 2/2 creature (rule 708.2a).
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
    // A token is what it is now: a Vehicle token is a creature while it is crewed.
    const isCreature = hasTypeNow(group, 'creature', token.cardTypes);
    const isLand = hasTypeNow(group, 'land', token.cardTypes);
    const pt =
      token.power !== null && token.toughness !== null
        ? currentPowerToughness(token.power.toString(), token.toughness.toString(), group.state)
        : null;
    return {
      name: currentName ?? token.name,
      isCreature,
      isLand,
      powerToughness: pt,
      printingId: copiedArt ? copiedArt.printingId : (tokenArt[tokenArtKey(token)] ?? null),
      vigilance: token.keywords.includes('vigilance') || granted,
      damage: group.state.markedDamage,
      faceIndex: copiedArt ? copiedArt.faceIndex : 0,
    };
  }

  if (kind.kind === 'ability') {
    const ab = kind.value;
    // The view names the source as it is now, such as what a copy copies, and its art.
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

  const faceIndex = 'currentFace' in group.state ? (group.state.currentFace ?? 0) : 0;
  const face = detail.faces.length > 1 ? detail.faces[faceIndex] : undefined;

  // A Room on the battlefield has the names of its unlocked halves (rule 709.5).
  const doors = 'doors' in group.state ? group.state.doors : [];
  const roomName = doors
    .filter((door) => door.unlocked)
    .map((door) => door.name)
    .join(' // ');
  // A copy has the name of what it copies (rule 707.2). The game sends the name of a permanent
  // that is not the printed one; a copy on the stack takes it from what it copies.
  const name =
    currentName ??
    (copied ? copiedName(copied, cardCache) : null) ??
    (roomName || (face ? face.name : detail.name));
  const typeLine = face ? face.typeLine : detail.typeLine;
  // The types in play now count when the game sent them: a crewed Vehicle is a creature.
  // Without them, the card's own types do.
  const printed: CardType[] = [
    ...(typeLine.includes('Creature') ? (['creature'] as const) : []),
    ...(typeLine.includes('Land') ? (['land'] as const) : []),
  ];
  const isCreature = hasTypeNow(group, 'creature', printed);
  const isLand = hasTypeNow(group, 'land', printed);
  const power = face ? face.power : detail.power;
  const toughness = face ? face.toughness : detail.toughness;
  const pt = power && toughness ? currentPowerToughness(power, toughness, group.state) : null;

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
  /** The card images, one per face shown side by side. Empty for a permanent with no art. */
  srcs: string[];
  /** What is in effect on the permanent: boosts, counters, granted keywords, damage. */
  notes: string[];
  /** The box of the card the pointer is on. */
  targetRect: DOMRect | null;
  /** The seat whose library and graveyard piles the zoom sits beside. */
  seat: number;
  pinned: boolean;
  /** The permanent of a pinned zoom, whose effects the player can look into. */
  permanent?: GroupView | Group | undefined;
  /** The card is in the hand, so the zoom shows above the open hand. */
  fromHand?: boolean | undefined;
  /** A dungeon card, with the venture marker on its room. */
  dungeon?: DungeonZoom | undefined;
}

/** A dungeon card to show large, with the printed text of each room's ability. */
export interface DungeonZoom {
  view: DungeonView;
  texts: (string | null)[];
  /** The printed card, when the dungeon has one. */
  art: DungeonArt | null;
}

/** Called when the pointer is on a card that can be zoomed. */
export type CardZoomHandler = (
  displayUrls: string[],
  targetRect: DOMRect | null,
  notes?: string[],
) => void;

/** Called when the pointer is on a dungeon card of the command zone. */
export type DungeonZoomHandler = (dungeon: DungeonZoom, targetRect: DOMRect) => void;

/**
 * Keeps the zoom of a card open after a right click. For a permanent it also gets what is in
 * effect on it, and the permanent, so the zoom can lead to the list of those effects.
 */
export type CardPinHandler = (
  displayUrls: string[],
  targetRect: DOMRect | null,
  notes?: string[],
  permanent?: GroupView | Group,
) => void;

const KEYWORD_NAMES: Record<KeywordId, string> = {
  deathtouch: 'Deathtouch',
  defender: 'Defender',
  doubleStrike: 'Double strike',
  firstStrike: 'First strike',
  flash: 'Flash',
  fuse: 'Fuse',
  flying: 'Flying',
  haste: 'Haste',
  hexproof: 'Hexproof',
  indestructible: 'Indestructible',
  lifelink: 'Lifelink',
  menace: 'Menace',
  reach: 'Reach',
  shroud: 'Shroud',
  trample: 'Trample',
  vigilance: 'Vigilance',
  startYourEngines: 'Start your engines!',
  spaceSculptor: 'Space sculptor',
  readAhead: 'Read ahead',
  entersPrepared: 'Enters prepared',
};

const signed = (n: number) => (n >= 0 ? `+${n.toString()}` : n.toString());

/** How long a layer step lasts, as a phrase that can follow what it does. */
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

const POWER_TOUGHNESS = /^(-?\d+)\/(-?\d+)$/;

/**
 * What is in effect on a permanent right now, one line each: what it is a copy of, changes to
 * power and toughness and granted keywords with how long each lasts and where it comes from,
 * counters, damage marked this turn, and summoning sickness. Printed values and counters are not effects of the trace.
 */
export function activeEffects(group: GroupView | Group, info: CardInfo): string[] {
  const s = group.state;
  const notes: string[] = [];
  if (s.faceDown && 'turnUpCost' in s) {
    notes.push(`Turns face up for ${formatManaCost(s.turnUpCost)}`);
  }
  const trace: LayerTraceStep[] = 'trace' in s && Array.isArray(s.trace) ? s.trace : [];
  let before: [number, number] | null = null;
  for (const step of trace) {
    const isEffect = step.duration !== null && step.characteristic !== 'base';
    // A copy effect (rule 707.2) replaces the copiable values, so its new power and toughness
    // are the copied object's printed numbers, not a change to them.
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
      const name = KEYWORD_NAMES[keyword];
      if (name) notes.push(`${name} ${durationPhrase(step)}`.trim());
    }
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

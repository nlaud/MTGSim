import type { CardDetail } from '../../generated/CardDetail';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { Qty } from '../../generated/Qty';
import type { TokenDef } from '../../generated/TokenDef';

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
  const p = Number(power);
  const t = Number(toughness);
  if (!Number.isInteger(p) || !Number.isInteger(t)) {
    return `${power}/${toughness}`;
  }
  const plus = Number(state.counters.p1P1 ?? '0');
  const minus = Number(state.counters.m1M1 ?? '0');
  const bonus = plus - minus;
  const nextPower = p + state.powerModifier + bonus;
  const nextToughness = t + state.toughnessModifier + bonus;
  return `${nextPower.toString()}/${nextToughness.toString()}`;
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

/** The key of a token definition in the token art cache. */
export function tokenArtKey(token: TokenDef): string {
  return JSON.stringify(token);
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
  const granted = group.state.grantedKeywords.includes('vigilance');
  if (!kind) {
    return {
      name: 'Face-down card',
      isCreature: false,
      isLand: false,
      powerToughness: null,
      printingId: null,
      vigilance: false,
      damage: group.state.markedDamage,
    };
  }

  if (kind.kind === 'token') {
    const token = kind.value;
    const isCreature = token.cardTypes.includes('creature');
    const isLand = token.cardTypes.includes('land');
    const pt =
      token.power !== null && token.toughness !== null
        ? currentPowerToughness(token.power.toString(), token.toughness.toString(), group.state)
        : null;
    return {
      name: token.name,
      isCreature,
      isLand,
      powerToughness: pt,
      printingId: tokenArt[tokenArtKey(token)] ?? null,
      vigilance: token.keywords.includes('vigilance') || granted,
      damage: group.state.markedDamage,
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
    };
  }

  const typeLine = detail.typeLine;
  const isCreature = typeLine.includes('Creature');
  const isLand = typeLine.includes('Land');
  const pt =
    detail.power && detail.toughness
      ? currentPowerToughness(detail.power, detail.toughness, group.state)
      : null;

  return {
    name: detail.name,
    isCreature,
    isLand,
    powerToughness: pt,
    printingId: detail.defaultPrintingId,
    vigilance: detail.keywords.some((k) => k.toLowerCase() === 'vigilance') || granted,
    damage: group.state.markedDamage,
  };
}

export interface ZoomState {
  src: string;
  /** The box of the card the pointer is on. */
  targetRect: DOMRect | null;
  /** The seat whose library and graveyard piles the zoom sits beside. */
  seat: number;
  pinned: boolean;
}

/** Called when the pointer is on a card that can be zoomed. */
export type CardZoomHandler = (displayUrl: string | null, targetRect: DOMRect | null) => void;

export interface MovePopoverState {
  groupId: GroupId;
  fromZone: { kind: string; seat?: number };
  maxQty: Qty;
  cardName: string;
  anchorRect?: DOMRect | null;
}

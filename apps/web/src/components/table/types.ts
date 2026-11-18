import type { CardDetail } from '../../generated/CardDetail';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { Qty } from '../../generated/Qty';

export type PointOfView = number | 'sandbox';

export interface CardInfo {
  name: string;
  isCreature: boolean;
  isLand: boolean;
  powerToughness: string | null;
  printingId: string | null;
}

/**
 * Extracts display information and classification from a group's state and the card catalog cache.
 */
export function getGroupCardInfo(
  group: GroupView | Group,
  cardCache: Record<string, CardDetail>,
): CardInfo {
  const kind = group.state.kind;
  if (!kind) {
    return {
      name: 'Face-down card',
      isCreature: false,
      isLand: false,
      powerToughness: null,
      printingId: null,
    };
  }

  if (kind.kind === 'token') {
    const token = kind.value;
    const isCreature = token.cardTypes.includes('creature');
    const isLand = token.cardTypes.includes('land');
    const pt =
      token.power !== null && token.toughness !== null
        ? `${token.power.toString()}/${token.toughness.toString()}`
        : null;
    return {
      name: token.name,
      isCreature,
      isLand,
      powerToughness: pt,
      printingId: null,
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
    };
  }

  const typeLine = detail.typeLine;
  const isCreature = typeLine.includes('Creature');
  const isLand = typeLine.includes('Land');
  const pt = detail.power && detail.toughness ? `${detail.power}/${detail.toughness}` : null;

  return {
    name: detail.name,
    isCreature,
    isLand,
    powerToughness: pt,
    printingId: detail.defaultPrintingId,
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

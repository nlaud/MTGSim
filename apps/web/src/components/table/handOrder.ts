import type { GroupId } from '../../generated/GroupId';

/**
 * The engine keeps a hand as counted groups with no order. The table shows every card
 * on its own and lets the player arrange them, so the client keeps the order as a list
 * of card keys. Each key stands for one card of one group: `<groupId>:<serial>`.
 */

/** A hand bigger than this shows one tile per group with a count, and cannot be arranged. */
export const HAND_CARD_LIMIT = 100;

export interface HandGroupCount {
  id: GroupId;
  /** The exact count, as a decimal string. */
  qty: string;
}

export function groupIdOfKey(key: string): GroupId {
  return Number(key.slice(0, key.indexOf(':')));
}

/** True when the hand is small enough to show card by card. Counts can be any size. */
export function canShowEachCard(groups: HandGroupCount[]): boolean {
  const total = groups.reduce((sum, group) => sum + BigInt(group.qty), 0n);
  return total <= BigInt(HAND_CARD_LIMIT);
}

/**
 * Brings a stored order up to date with the hand.
 * - Keys of cards still in the hand keep their place.
 * - When a group shrinks, the keys in `preferRemove` go first (the card the player
 *   clicked to play or picked to discard), then the keys nearest the end.
 * - New cards get fresh keys from `nextSerial` at the right end, in group order.
 * Returns null when the hand is too big to show card by card.
 */
export function reconcileHandOrder(
  previous: readonly string[],
  groups: HandGroupCount[],
  preferRemove: ReadonlySet<string>,
  nextSerial: () => number,
): string[] | null {
  if (!canShowEachCard(groups)) {
    return null;
  }
  const want = new Map<GroupId, number>(groups.map((g) => [g.id, Number(g.qty)]));

  // Per group, the keys to drop: preferred keys first, then from the end of the order.
  const kept = new Set<string>();
  for (const [id, count] of want) {
    const keys = previous.filter((key) => groupIdOfKey(key) === id);
    const ordered = [
      ...keys.filter((key) => !preferRemove.has(key)),
      ...keys.filter((key) => preferRemove.has(key)),
    ];
    for (const key of ordered.slice(0, count)) {
      kept.add(key);
    }
  }

  const next = previous.filter((key) => kept.has(key));
  for (const group of groups) {
    const have = next.filter((key) => groupIdOfKey(key) === group.id).length;
    for (let i = have; i < Number(group.qty); i++) {
      next.push(`${group.id.toString()}:${nextSerial().toString()}`);
    }
  }
  return next;
}

/** True when `order` holds exactly the cards of `groups`. */
export function orderMatchesHand(order: readonly string[], groups: HandGroupCount[]): boolean {
  if (!canShowEachCard(groups)) {
    return false;
  }
  const counts = new Map<GroupId, number>();
  for (const key of order) {
    const id = groupIdOfKey(key);
    counts.set(id, (counts.get(id) ?? 0) + 1);
  }
  if (counts.size !== groups.length) {
    return false;
  }
  return groups.every((g) => counts.get(g.id) === Number(g.qty));
}

/** Moves the key at `from` so that it ends up at index `to`. */
export function moveKey(order: readonly string[], from: number, to: number): string[] {
  const next = [...order];
  const [key] = next.splice(from, 1);
  if (key === undefined) {
    return next;
  }
  next.splice(Math.max(0, Math.min(to, next.length)), 0, key);
  return next;
}

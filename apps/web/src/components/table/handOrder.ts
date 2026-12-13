import type { GroupId } from '../../generated/GroupId';

export const HAND_CARD_LIMIT = 100;

export interface HandGroupCount {
  id: GroupId;
  qty: string;
}

export function groupIdOfKey(key: string): GroupId {
  return Number(key.slice(0, key.indexOf(':')));
}

export function canShowEachCard(groups: HandGroupCount[]): boolean {
  const total = groups.reduce((sum, group) => sum + BigInt(group.qty), 0n);
  return total <= BigInt(HAND_CARD_LIMIT);
}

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

export function moveKey(order: readonly string[], from: number, to: number): string[] {
  const next = [...order];
  const [key] = next.splice(from, 1);
  if (key === undefined) {
    return next;
  }
  next.splice(Math.max(0, Math.min(to, next.length)), 0, key);
  return next;
}

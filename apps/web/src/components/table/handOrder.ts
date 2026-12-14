import type { GroupId } from '../../generated/GroupId';

export const HAND_CARD_LIMIT = 100;

export interface HandGroupCount {
  id: GroupId;
  qty: string;
}

export type HandCardKey = `${GroupId}:${number}`;

export type GroupPickKey = `${GroupId}:pick${number}`;

export function handCardKey(groupId: GroupId, serial: number): HandCardKey {
  return `${groupId.toString()}:${serial.toString()}` as HandCardKey;
}

export function groupPickKey(groupId: GroupId, pick: number): GroupPickKey {
  return `${groupId.toString()}:pick${pick.toString()}` as GroupPickKey;
}

export function isHandCardKey(key: HandCardKey | GroupPickKey): key is HandCardKey {
  return !key.includes(':pick');
}

export function groupIdOfKey(key: HandCardKey | GroupPickKey): GroupId {
  return Number(key.slice(0, key.indexOf(':')));
}

export function canShowEachCard(groups: HandGroupCount[]): boolean {
  const total = groups.reduce((sum, group) => sum + BigInt(group.qty), 0n);
  return total <= BigInt(HAND_CARD_LIMIT);
}

export function reconcileHandOrder(
  previous: readonly HandCardKey[],
  groups: HandGroupCount[],
  preferRemove: ReadonlySet<HandCardKey>,
  nextSerial: () => number,
): HandCardKey[] | null {
  if (!canShowEachCard(groups)) {
    return null;
  }
  const want = new Map<GroupId, number>(groups.map((g) => [g.id, Number(g.qty)]));

  const kept = new Set<HandCardKey>();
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
      next.push(handCardKey(group.id, nextSerial()));
    }
  }
  return next;
}

export function orderMatchesHand(order: readonly HandCardKey[], groups: HandGroupCount[]): boolean {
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

export function moveKey<K>(order: readonly K[], from: number, to: number): K[] {
  const next = [...order];
  const [key] = next.splice(from, 1);
  if (key === undefined) {
    return next;
  }
  next.splice(Math.max(0, Math.min(to, next.length)), 0, key);
  return next;
}

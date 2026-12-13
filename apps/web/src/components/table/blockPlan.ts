import type { BlockAssignment } from '../../generated/BlockAssignment';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { Qty } from '../../generated/Qty';
import type { PendingPart } from './types';

export interface PendingBlock {
  id: number;
  blocker: GroupId;
  blockers: Qty;
  attacker: GroupId;
  attackers: Qty;
  joins: number | null;
}

type AnyGroup = GroupView | Group;

export function toAssignments(blocks: readonly PendingBlock[]): BlockAssignment[] {
  const index = new Map(blocks.map((b, i) => [b.id, i]));
  return blocks.map((b) => ({
    blocker: b.blocker,
    blockers: b.blockers,
    attacker: b.attacker,
    attackers: b.attackers,
    withBlock: b.joins === null ? null : (index.get(b.joins) ?? null),
  }));
}

export function removeBlock(blocks: readonly PendingBlock[], id: number): PendingBlock[] {
  const rest = blocks.filter((b) => b.id !== id);
  const heir = rest.find((b) => b.joins === id);
  if (!heir) return rest;
  return rest.map((b) => {
    if (b.id === heir.id) return { ...b, joins: null };
    if (b.joins === id) return { ...b, joins: heir.id };
    return b;
  });
}

export function freeBlockers(blocks: readonly PendingBlock[], blocker: AnyGroup): bigint {
  const used = blocks
    .filter((b) => b.blocker === blocker.id)
    .reduce((sum, b) => sum + BigInt(b.blockers), 0n);
  return BigInt(blocker.qty) - used;
}

export function attackersLeft(blocks: readonly PendingBlock[], attacker: AnyGroup): bigint {
  const pile = BigInt(attacker.qty);
  if (pile <= 1n) return 1n;
  const taken = blocks
    .filter((b) => b.attacker === attacker.id && b.joins === null)
    .reduce((sum, b) => sum + BigInt(b.attackers), 0n);
  return pile - taken;
}

export const blockerPartKey = (id: number) => `block-${id.toString()}`;
export const blockedPartKey = (id: number) => `blocked-${id.toString()}`;

export function blockOfPart(part: PendingPart | undefined): number | null {
  const match = part ? /^(?:block|blocked)-(\d+)$/.exec(part.key) : null;
  return match?.[1] === undefined ? null : Number(match[1]);
}

export function blockParts(
  blocks: readonly PendingBlock[],
  battlefield: readonly AnyGroup[],
): Map<GroupId, PendingPart[]> {
  const parts = new Map<GroupId, PendingPart[]>();
  const add = (id: GroupId, part: PendingPart) => {
    parts.set(id, [...(parts.get(id) ?? []), part]);
  };
  const piles = new Set(battlefield.filter((g) => BigInt(g.qty) > 1n).map((g) => g.id));
  for (const b of blocks) {
    add(b.blocker, { key: blockerPartKey(b.id), qty: b.blockers, role: 'block' });
    if (b.joins === null && piles.has(b.attacker)) {
      add(b.attacker, { key: blockedPartKey(b.id), qty: b.attackers, role: 'blocked' });
    }
  }
  return parts;
}

export function blockedPart(
  blocks: readonly PendingBlock[],
  block: PendingBlock,
  battlefield: readonly AnyGroup[],
): string | undefined {
  const attacker = battlefield.find((g) => g.id === block.attacker);
  if (!attacker || BigInt(attacker.qty) <= 1n) return undefined;
  const root = block.joins === null ? block : blocks.find((b) => b.id === block.joins);
  return root ? blockedPartKey(root.id) : undefined;
}

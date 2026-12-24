import type { AttackTarget } from '../../generated/AttackTarget';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import { blockedPart, blockerPartKey } from './blockPlan';
import type { PendingBlock } from './blockPlan';
import type { PendingPart } from './types';

export interface CombatLink {
  from: GroupId;
  fromPart?: string | undefined;
  to: { kind: 'group'; id: GroupId; part?: string | undefined } | { kind: 'player'; seat: number };
  role: 'attack' | 'block';
  pending: boolean;
}

export function combatLinks(
  battlefield: readonly (GroupView | Group)[],
  pendingAttacks: ReadonlyMap<GroupId, { defender: AttackTarget }>,
  pendingBlocks: readonly PendingBlock[],
  attackParts: ReadonlyMap<GroupId, readonly PendingPart[]> = new Map(),
  blockedAttackers: readonly GroupId[] = [],
): CombatLink[] {
  const links: CombatLink[] = [];
  const present = new Set<GroupId>(battlefield.map((g) => g.id));
  const blocked = new Map<GroupId, bigint>();
  const addBlock = (attacker: GroupId, qty: string) => {
    blocked.set(attacker, (blocked.get(attacker) ?? 0n) + BigInt(qty));
  };
  for (const b of pendingBlocks) if (b.joins === null) addBlock(b.attacker, b.attackers);
  for (const g of battlefield) {
    if (g.state.blocking !== null) addBlock(g.state.blocking, g.qty);
  }
  const stayBlocked = new Set(blockedAttackers);
  const blockedBands = new Set(
    battlefield
      .filter((g) => g.state.band !== null && (blocked.has(g.id) || stayBlocked.has(g.id)))
      .map((g) => g.state.band),
  );
  for (const g of battlefield) {
    const isBlocked =
      stayBlocked.has(g.id) ||
      blockedBands.has(g.state.band) ||
      (blocked.get(g.id) ?? 0n) >= BigInt(g.qty);
    if (g.state.attacking !== null && !isBlocked) {
      const target = g.state.attacking;
      links.push({
        from: g.id,
        to:
          target.kind === 'player'
            ? { kind: 'player', seat: target.value }
            : { kind: 'group', id: target.value },
        role: 'attack',
        pending: false,
      });
    }
    if (g.state.blocking !== null && present.has(g.state.blocking)) {
      links.push({
        from: g.id,
        to: { kind: 'group', id: g.state.blocking },
        role: 'block',
        pending: false,
      });
    }
  }
  for (const [id, attack] of pendingAttacks) {
    const parts = attackParts.get(id) ?? [{ key: 'attack' }];
    for (const { key } of parts) {
      links.push({
        from: id,
        fromPart: key,
        to:
          attack.defender.kind === 'player'
            ? { kind: 'player', seat: attack.defender.value }
            : { kind: 'group', id: attack.defender.value },
        role: 'attack',
        pending: true,
      });
    }
  }
  for (const block of pendingBlocks) {
    links.push({
      from: block.blocker,
      fromPart: blockerPartKey(block.id),
      to: {
        kind: 'group',
        id: block.attacker,
        part: blockedPart(pendingBlocks, block, battlefield),
      },
      role: 'block',
      pending: true,
    });
  }
  return links;
}

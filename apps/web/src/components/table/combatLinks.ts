import type { AttackTarget } from '../../generated/AttackTarget';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import { blockedPart, blockerPartKey } from './blockPlan';
import type { PendingBlock } from './blockPlan';

/** One combat relation to draw: an attacker and its defender, or a blocker and its attacker. */
export interface CombatLink {
  from: GroupId;
  /** The part of the pile the arrow leaves from. Without one, the rest of the pile. */
  fromPart?: string | undefined;
  to: { kind: 'group'; id: GroupId; part?: string | undefined } | { kind: 'player'; seat: number };
  role: 'attack' | 'block';
  /** Picked but not declared yet. */
  pending: boolean;
}

/**
 * The combat relations on the battlefield: declared attacks and blocks from the game state,
 * and picks that the deciding player has not sent yet.
 */
export function combatLinks(
  battlefield: readonly (GroupView | Group)[],
  pendingAttacks: ReadonlyMap<GroupId, { defender: AttackTarget }>,
  pendingBlocks: readonly PendingBlock[],
): CombatLink[] {
  const links: CombatLink[] = [];
  const present = new Set<GroupId>(battlefield.map((g) => g.id));
  // A block covers some attackers of a pile. An attacker group that is blocked all the way
  // points only at its blockers; one with attackers left still points at the player.
  const blocked = new Map<GroupId, bigint>();
  const addBlock = (attacker: GroupId, qty: string) => {
    blocked.set(attacker, (blocked.get(attacker) ?? 0n) + BigInt(qty));
  };
  for (const b of pendingBlocks) if (b.joins === null) addBlock(b.attacker, b.attackers);
  for (const g of battlefield) {
    if (g.state.blocking !== null) addBlock(g.state.blocking, g.qty);
  }
  for (const g of battlefield) {
    if (g.state.attacking !== null && (blocked.get(g.id) ?? 0n) < BigInt(g.qty)) {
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
    // A blocker whose attacker has left the battlefield points at nothing.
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
    links.push({
      from: id,
      fromPart: 'attack',
      to:
        attack.defender.kind === 'player'
          ? { kind: 'player', seat: attack.defender.value }
          : { kind: 'group', id: attack.defender.value },
      role: 'attack',
      pending: true,
    });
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

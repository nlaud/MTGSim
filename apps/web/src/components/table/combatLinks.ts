import type { BlockAssignment } from '../../generated/BlockAssignment';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';

/** One combat relation to draw: an attacker and its defender, or a blocker and its attacker. */
export interface CombatLink {
  from: GroupId;
  to: { kind: 'group'; id: GroupId } | { kind: 'player'; seat: number };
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
  pendingAttacks: ReadonlyMap<GroupId, { defender: number }>,
  pendingBlocks: readonly BlockAssignment[],
): CombatLink[] {
  const links: CombatLink[] = [];
  const present = new Set<GroupId>(battlefield.map((g) => g.id));
  // A block covers some attackers of a pile. An attacker group that is blocked all the way
  // points only at its blockers; one with attackers left still points at the player.
  const blocked = new Map<GroupId, bigint>();
  const addBlock = (attacker: GroupId, qty: string) => {
    blocked.set(attacker, (blocked.get(attacker) ?? 0n) + BigInt(qty));
  };
  for (const b of pendingBlocks) addBlock(b.attacker, b.attackers);
  for (const g of battlefield) {
    if (g.state.blocking !== null) addBlock(g.state.blocking, g.qty);
  }
  for (const g of battlefield) {
    if (g.state.attacking !== null && (blocked.get(g.id) ?? 0n) < BigInt(g.qty)) {
      links.push({
        from: g.id,
        to: { kind: 'player', seat: g.state.attacking },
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
      to: { kind: 'player', seat: attack.defender },
      role: 'attack',
      pending: true,
    });
  }
  for (const { blocker, attacker } of pendingBlocks) {
    links.push({
      from: blocker,
      to: { kind: 'group', id: attacker },
      role: 'block',
      pending: true,
    });
  }
  return links;
}

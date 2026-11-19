import { describe, expect, it } from 'vitest';
import type { Group } from '../../generated/Group';
import { combatLinks } from './combatLinks';

const creature = (id: number, attacking: number | null, blocking: number | null, qty = '1') =>
  ({ id, qty, pinned: false, state: { attacking, blocking } }) as unknown as Group;

const block = (blocker: number, blockers: string, attacker: number, attackers: string) => ({
  blocker,
  blockers,
  attacker,
  attackers,
});

describe('combatLinks', () => {
  it('links attackers to players and blockers to attackers, declared and picked', () => {
    const battlefield = [
      creature(1, 1, null),
      creature(2, null, 1),
      creature(3, null, null),
      creature(5, 1, null),
    ];
    const links = combatLinks(battlefield, new Map([[3, { defender: 1 }]]), [
      block(4, '1', 1, '1'),
    ]);
    // Attacker 1 is blocked, so only its blockers point at it.
    expect(links).toEqual([
      { from: 2, to: { kind: 'group', id: 1 }, role: 'block', pending: false },
      { from: 5, to: { kind: 'player', seat: 1 }, role: 'attack', pending: false },
      { from: 3, to: { kind: 'player', seat: 1 }, role: 'attack', pending: true },
      { from: 4, to: { kind: 'group', id: 1 }, role: 'block', pending: true },
    ]);
  });

  it('keeps the player arrow of a pile while some of its attackers are unblocked', () => {
    const pile = creature(1, 1, null, '3');
    const one = combatLinks([pile], new Map(), [block(4, '1', 1, '1')]);
    expect(one.filter((l) => l.role === 'attack')).toHaveLength(1);
    // Four blockers on two of the three attackers leave one attacker unblocked.
    const two = combatLinks([pile], new Map(), [block(4, '4', 1, '2')]);
    expect(two.filter((l) => l.role === 'attack')).toHaveLength(1);
    const all = combatLinks([pile], new Map(), [block(4, '3', 1, '3')]);
    expect(all.filter((l) => l.role === 'attack')).toHaveLength(0);
  });

  it('drops the arrow of a blocker whose attacker has left the battlefield', () => {
    // The attacker died to first strike damage, and its blocker still names it.
    const links = combatLinks([creature(2, null, 9)], new Map(), []);
    expect(links).toEqual([]);
  });
});

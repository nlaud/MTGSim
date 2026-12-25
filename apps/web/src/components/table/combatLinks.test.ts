import { describe, expect, it } from 'vitest';
import { combatLinks } from './combatLinks';
import { permanent } from './testGroups';

const creature = (id: number, attacking: number | null, blocking: number | null, qty = '1') =>
  permanent(
    id,
    'creature',
    {
      attacking: attacking !== null ? { kind: 'player', value: attacking } : null,
      blocking,
    },
    qty,
  );

let nextId = 0;
const block = (
  blocker: number,
  blockers: string,
  attacker: number,
  attackers: string,
  joins: number | null = null,
) => ({ id: nextId++, blocker, blockers, attacker, attackers, joins });

describe('combatLinks', () => {
  it('drops the arrow to the player of every creature in a blocked band', () => {
    const banded = (id: number, band: number) =>
      permanent(id, 'creature', { attacking: { kind: 'player', value: 1 }, band });
    const links = combatLinks([banded(1, 0), banded(2, 0), banded(3, 1)], new Map(), [
      block(4, '1', 1, '1'),
    ]);
    expect(links.filter((link) => link.role === 'attack').map((link) => link.from)).toEqual([3]);
  });

  it('links attackers to players and blockers to attackers, declared and picked', () => {
    const battlefield = [
      creature(1, 1, null),
      creature(2, null, 1),
      creature(3, null, null),
      creature(5, 1, null),
    ];
    const picked = block(4, '1', 1, '1');
    const links = combatLinks(
      battlefield,
      new Map([[3, { defender: { kind: 'player', value: 1 } }]]),
      [picked],
    );
    expect(links).toEqual([
      { from: 2, to: { kind: 'group', id: 1 }, role: 'block', pending: false },
      { from: 5, to: { kind: 'player', seat: 1 }, role: 'attack', pending: false },
      {
        from: 3,
        fromPart: 'attack',
        to: { kind: 'player', seat: 1 },
        role: 'attack',
        pending: true,
      },
      {
        from: 4,
        fromPart: `block-${picked.id.toString()}`,
        to: { kind: 'group', id: 1 },
        role: 'block',
        pending: true,
      },
    ]);
  });

  it('drops the player arrow of a blocked attacker whose blocker is gone', () => {
    const links = combatLinks(
      [creature(1, 1, null), creature(2, 1, null)],
      new Map(),
      [],
      new Map(),
      [1],
    );
    expect(links.map((link) => link.from)).toEqual([2]);
  });

  it('keeps the player arrow of a pile while some of its attackers are unblocked', () => {
    const pile = creature(1, 1, null, '3');
    const one = combatLinks([pile], new Map(), [block(4, '1', 1, '1')]);
    expect(one.filter((l) => l.role === 'attack')).toHaveLength(1);
    const two = combatLinks([pile], new Map(), [block(4, '4', 1, '2')]);
    expect(two.filter((l) => l.role === 'attack')).toHaveLength(1);
    const all = combatLinks([pile], new Map(), [block(4, '3', 1, '3')]);
    expect(all.filter((l) => l.role === 'attack')).toHaveLength(0);
  });

  it('points each block at the attackers it took from a pile, and a joining block at the same', () => {
    const pile = creature(1, 1, null, '3');
    const first = block(4, '3', 1, '1');
    const second = block(4, '1', 1, '1');
    const joining = block(6, '1', 1, '1', first.id);
    const links = combatLinks([pile], new Map(), [first, second, joining]);
    expect(links.filter((l) => l.role === 'block').map((l) => [l.fromPart, l.to])).toEqual([
      [
        `block-${first.id.toString()}`,
        { kind: 'group', id: 1, part: `blocked-${first.id.toString()}` },
      ],
      [
        `block-${second.id.toString()}`,
        { kind: 'group', id: 1, part: `blocked-${second.id.toString()}` },
      ],
      [
        `block-${joining.id.toString()}`,
        { kind: 'group', id: 1, part: `blocked-${first.id.toString()}` },
      ],
    ]);
    expect(links.filter((l) => l.role === 'attack')).toHaveLength(1);
  });

  it('drops the arrow of a blocker whose attacker has left the battlefield', () => {
    const links = combatLinks([creature(2, null, 9)], new Map(), []);
    expect(links).toEqual([]);
  });
});

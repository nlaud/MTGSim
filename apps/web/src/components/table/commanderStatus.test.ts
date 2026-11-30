import { describe, expect, it } from 'vitest';
import type { CommanderView } from '../../generated/CommanderView';
import {
  COMMANDER_DAMAGE_WARN,
  commanderSlots,
  damageChips,
  damageLevel,
  taxOf,
} from './commanderStatus';
import { makeCardDetail, makeGroupView, makeObjectViewState } from './testGroups';

describe('commanderStatus', () => {
  it('determines damage level correctly based on limit and warning threshold', () => {
    expect(damageLevel('0', '21')).toBe('none');
    expect(damageLevel('9', '21')).toBe('none');
    expect(damageLevel(COMMANDER_DAMAGE_WARN.toString(), '21')).toBe('warn');
    expect(damageLevel('20', '21')).toBe('warn');
    expect(damageLevel('21', '21')).toBe('lethal');
    expect(damageLevel('25', '21')).toBe('lethal');

    // Without damage limit (null)
    expect(damageLevel('9', null)).toBe('none');
    expect(damageLevel('10', null)).toBe('warn');
    expect(damageLevel('30', null)).toBe('warn');
  });

  it('builds damage chips only for commanders that dealt damage', () => {
    const commanders: CommanderView[] = [
      {
        commander: 0,
        cardId: 'c1',
        owner: 0,
        tax: '0',
        castCount: 0,
        damageTaken: ['0', '5', '12', '21'],
      },
      {
        commander: 1,
        cardId: 'c2',
        owner: 1,
        tax: '2',
        castCount: 1,
        damageTaken: ['0', '0', '0', '0'],
      },
    ];

    const cardCache = {
      c1: makeCardDetail('Commander 1', { oracleId: 'c1' }),
      c2: makeCardDetail('Commander 2', { oracleId: 'c2' }),
    };

    // Seat 0 took no damage
    expect(damageChips(commanders, 0, '21', cardCache)).toEqual([]);

    // Seat 1 took 5 damage (none)
    const chipsSeat1 = damageChips(commanders, 1, '21', cardCache);
    expect(chipsSeat1).toHaveLength(1);
    expect(chipsSeat1[0]).toMatchObject({
      commander: 0,
      from: 0,
      damage: '5',
      level: 'none',
    });

    // Seat 2 took 12 damage (warn)
    const chipsSeat2 = damageChips(commanders, 2, '21', cardCache);
    expect(chipsSeat2).toHaveLength(1);
    expect(chipsSeat2[0]?.level).toBe('warn');

    // Seat 3 took 21 damage (lethal)
    const chipsSeat3 = damageChips(commanders, 3, '21', cardCache);
    expect(chipsSeat3).toHaveLength(1);
    expect(chipsSeat3[0]?.level).toBe('lethal');
  });

  it('computes slots and tax for commanders', () => {
    const commanders: CommanderView[] = [
      {
        commander: 0,
        cardId: 'c1',
        owner: 0,
        tax: '4',
        castCount: 2,
        damageTaken: ['0'],
      },
    ];
    const groupInZone = makeGroupView(10, {
      state: makeObjectViewState({ commander: 0 }),
    });

    const slots = commanderSlots(commanders, [groupInZone], 0);
    expect(slots).toHaveLength(1);
    expect(slots[0]?.group).toBe(groupInZone);
    const first = commanders[0];
    expect(first).toBeDefined();
    if (first) {
      expect(taxOf(first)).toBe(4);
    }

    // When commander is away from command zone
    const emptySlots = commanderSlots(commanders, [], 0);
    expect(emptySlots).toHaveLength(1);
    expect(emptySlots[0]?.group).toBeNull();
  });
});

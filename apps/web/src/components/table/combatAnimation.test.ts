import { describe, expect, it } from 'vitest';
import type { CombatDamageEvent } from '../../generated/CombatDamageEvent';
import { newCombatDamage, playCombatDamageSmash } from './combatAnimation';

const hit = (source: number, amount: string): CombatDamageEvent => ({
  source,
  target: { kind: 'player', value: 1 },
  amount,
});

describe('combatAnimation', () => {
  it('handles empty events gracefully', async () => {
    await expect(playCombatDamageSmash([])).resolves.toBeUndefined();
  });

  it('plays only the damage that an update adds', () => {
    const first = [hit(1, '3')];
    const both = [hit(1, '3'), hit(2, '4')];
    expect(newCombatDamage([], first)).toEqual(first);
    expect(newCombatDamage(first, first)).toEqual([]);
    expect(newCombatDamage(first, both)).toEqual([hit(2, '4')]);
    expect(newCombatDamage(both, [])).toEqual([]);
  });

  it('plays all damage of a new combat', () => {
    expect(newCombatDamage([hit(1, '3')], [hit(5, '2')])).toEqual([hit(5, '2')]);
  });
});

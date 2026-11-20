import { describe, expect, it } from 'vitest';
import type { CombatDamageEvent } from '../../generated/CombatDamageEvent';
import { combatCharges, newCombatDamage, playCombatDamageSmash } from './combatAnimation';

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

  it('pairs an attacker and its blocker into one stop where both take damage', () => {
    const events: CombatDamageEvent[] = [
      { source: 1, target: { kind: 'group', value: 2 }, amount: '3' },
      { source: 3, target: { kind: 'player', value: 1 }, amount: '2' },
      { source: 2, target: { kind: 'group', value: 1 }, amount: '1' },
    ];
    expect(combatCharges(events, new Set([1, 3]))).toEqual([
      { source: 1, stops: [{ target: { kind: 'group', value: 2 }, dealt: '3', taken: '1' }] },
      { source: 3, stops: [{ target: { kind: 'player', value: 1 }, dealt: '2', taken: null }] },
    ]);
  });

  it('moves a trampler through each blocker in order and then into the player', () => {
    const events: CombatDamageEvent[] = [
      { source: 1, target: { kind: 'group', value: 2 }, amount: '2' },
      { source: 1, target: { kind: 'group', value: 3 }, amount: '3' },
      { source: 1, target: { kind: 'player', value: 1 }, amount: '2' },
      { source: 3, target: { kind: 'group', value: 1 }, amount: '1' },
      { source: 2, target: { kind: 'group', value: 1 }, amount: '4' },
    ];
    expect(combatCharges(events, new Set([1]))).toEqual([
      {
        source: 1,
        stops: [
          { target: { kind: 'group', value: 2 }, dealt: '2', taken: '4' },
          { target: { kind: 'group', value: 3 }, dealt: '3', taken: '1' },
          { target: { kind: 'player', value: 1 }, dealt: '2', taken: null },
        ],
      },
    ]);
  });

  it('lets a blocker strike on its own when its attacker dealt it nothing', () => {
    const events: CombatDamageEvent[] = [
      { source: 2, target: { kind: 'group', value: 1 }, amount: '4' },
    ];
    expect(combatCharges(events, new Set([1]))).toEqual([
      { source: 2, stops: [{ target: { kind: 'group', value: 1 }, dealt: '4', taken: null }] },
    ]);
  });
});

import { describe, expect, it } from 'vitest';
import type { Ability } from '../../generated/Ability';
import type { GroupView } from '../../generated/GroupView';
import type { PriorityAction } from '../../generated/PriorityAction';
import { classLevelBars, classLevelCount, nextLevelUp } from './classLevel';
import { tileBadges } from './tileBadges';

const bar = (level: number, generic: number): Ability =>
  ({
    activated: {
      costs: [{ mana: { generic, white: 1 } }],
      effects: [{ setClassLevel: { level } }],
      isManaAbility: false,
      restrictions: [],
    },
  }) as unknown as Ability;

const abilities: Ability[] = [
  { activated: { costs: ['tap'], effects: [], isManaAbility: false, restrictions: [] } } as never,
  bar(2, 1),
  bar(3, 2),
];

const classGroup = (classLevel: number): GroupView =>
  ({
    id: 7,
    qty: '1',
    state: {
      classLevel,
      abilities,
      counters: {},
      protector: null,
      sector: null,
      storedDieRolls: [],
    },
  }) as unknown as GroupView;

const legal = (abilityIndex: number): PriorityAction =>
  ({ kind: 'activateAbility', groupId: 7, abilityIndex }) as unknown as PriorityAction;

describe('Class levels on the table', () => {
  it('reads the level bars in level order', () => {
    expect(classLevelBars(abilities).map((b) => [b.abilityIndex, b.level])).toEqual([
      [1, 2],
      [2, 3],
    ]);
    expect(classLevelCount(abilities)).toBe(3);
    expect(classLevelCount([])).toBeNull();
  });

  it('offers the next level only when the engine lists its activation', () => {
    expect(nextLevelUp(classGroup(1), [legal(1)])?.level).toBe(2);
    expect(nextLevelUp(classGroup(2), [legal(2)])?.level).toBe(3);
    expect(nextLevelUp(classGroup(1), [legal(2)])).toBeNull();
    expect(nextLevelUp(classGroup(3), [legal(1), legal(2)])).toBeNull();
    expect(nextLevelUp(classGroup(0), [legal(1)])).toBeNull();
  });

  it('shows the level on the tile', () => {
    expect(tileBadges(classGroup(2)).find((b) => b.kind === 'class')?.text).toBe('Level 2/3');
    expect(tileBadges(classGroup(0)).some((b) => b.kind === 'class')).toBe(false);
  });
});

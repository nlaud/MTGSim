import { describe, expect, it } from 'vitest';
import type { Ability } from '../../generated/Ability';
import type { GroupView } from '../../generated/GroupView';
import { classLevelBars, classLevelCount } from './classLevel';
import { makeGroupView, makeObjectViewState } from './testGroups';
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
  makeGroupView(7, { state: makeObjectViewState({ classLevel, abilities }) });

describe('Class levels on the table', () => {
  it('reads the level bars in level order', () => {
    expect(classLevelBars(abilities).map((b) => [b.abilityIndex, b.level])).toEqual([
      [1, 2],
      [2, 3],
    ]);
    expect(classLevelCount(abilities)).toBe(3);
    expect(classLevelCount([])).toBeNull();
  });

  it('shows the level on the tile', () => {
    expect(tileBadges(classGroup(2)).find((b) => b.kind === 'class')?.text).toBe('Level 2/3');
    expect(tileBadges(classGroup(0)).some((b) => b.kind === 'class')).toBe(false);
  });
});

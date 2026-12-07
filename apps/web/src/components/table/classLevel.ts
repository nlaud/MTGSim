import type { Ability } from '../../generated/Ability';
import type { Cost } from '../../generated/Cost';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import type { PriorityAction } from '../../generated/PriorityAction';

/** A level bar of a Class: the ability that makes the Class level N for a cost (rule 717.2). */
export interface ClassLevelBar {
  abilityIndex: number;
  level: number;
  costs: Cost[];
}

/** The level bars of a Class in level order, read from its abilities. */
export function classLevelBars(abilities: readonly Ability[]): ClassLevelBar[] {
  const bars: ClassLevelBar[] = [];
  abilities.forEach((ability, abilityIndex) => {
    if (!('activated' in ability)) return;
    for (const effect of ability.activated.effects) {
      if (typeof effect === 'object' && 'setClassLevel' in effect) {
        bars.push({
          abilityIndex,
          level: effect.setClassLevel.level,
          costs: ability.activated.costs,
        });
      }
    }
  });
  return bars.sort((a, b) => a.level - b.level);
}

/** The number of levels of a Class, or null when it has no level bars. */
export function classLevelCount(abilities: readonly Ability[]): number | null {
  const bars = classLevelBars(abilities);
  if (bars.length === 0) return null;
  return Math.max(1, ...bars.map((bar) => bar.level));
}

/**
 * The level bar the player can use now on a Class permanent: the next level, when the
 * engine lists its activation as legal.
 */
export function nextLevelUp(
  group: GroupView | Group,
  actions: readonly PriorityAction[],
): ClassLevelBar | null {
  const state = group.state;
  if (!('classLevel' in state) || state.classLevel < 1 || !('abilities' in state)) return null;
  const next = classLevelBars(state.abilities).find((bar) => bar.level === state.classLevel + 1);
  if (!next) return null;
  const legal = actions.some(
    (a) =>
      a.kind === 'activateAbility' &&
      a.groupId === group.id &&
      a.abilityIndex === next.abilityIndex,
  );
  return legal ? next : null;
}

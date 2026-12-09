import type { Ability } from '../../generated/Ability';
import type { Cost } from '../../generated/Cost';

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

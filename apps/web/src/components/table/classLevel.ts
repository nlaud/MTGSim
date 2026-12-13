import type { Ability } from '../../generated/Ability';
import type { Cost } from '../../generated/Cost';

export interface ClassLevelBar {
  abilityIndex: number;
  level: number;
  costs: Cost[];
}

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

export function classLevelCount(abilities: readonly Ability[]): number | null {
  const bars = classLevelBars(abilities);
  if (bars.length === 0) return null;
  return Math.max(1, ...bars.map((bar) => bar.level));
}

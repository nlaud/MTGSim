import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';

export type OutsideZone = 'graveyard' | 'exile' | 'command' | 'companion' | 'library';

export const ZONE_NAME: Record<OutsideZone, string> = {
  graveyard: 'Graveyard',
  exile: 'Exile',
  command: 'Command',
  companion: 'Companion',
  library: 'Library',
};

export interface OutsideCard {
  group: GroupView | Group;
  zone: OutsideZone;
  suspended?: boolean;
}

export function outsideHandCards(
  ids: GroupId[],
  graveyard: (GroupView | Group)[],
  exile: (GroupView | Group)[],
  command: (GroupView | Group)[],
  outsideGame: (GroupView | Group)[] = [],
  suspended: GroupId[] = [],
  libraryTop: GroupView | Group | null = null,
): OutsideCard[] {
  const zones: [OutsideZone, (GroupView | Group)[]][] = [
    ['graveyard', graveyard],
    ['exile', exile],
    ['command', command],
    ['companion', outsideGame],
    ['library', libraryTop ? [{ ...libraryTop, qty: '1' }] : []],
  ];
  return [...new Set([...ids, ...suspended])].flatMap((id) => {
    for (const [zone, groups] of zones) {
      const group = groups.find((g) => g.id === id);
      if (group) return [{ group, zone, ...(suspended.includes(id) ? { suspended: true } : {}) }];
    }
    return [];
  });
}

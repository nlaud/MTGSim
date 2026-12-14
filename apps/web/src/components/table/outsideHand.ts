import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';

export type OutsideZone = 'graveyard' | 'exile' | 'command' | 'companion';

export const ZONE_NAME: Record<OutsideZone, string> = {
  graveyard: 'Graveyard',
  exile: 'Exile',
  command: 'Command',
  companion: 'Companion',
};

export interface OutsideCard {
  group: GroupView | Group;
  zone: OutsideZone;
}

export function outsideHandCards(
  ids: GroupId[],
  graveyard: (GroupView | Group)[],
  exile: (GroupView | Group)[],
  command: (GroupView | Group)[],
  outsideGame: (GroupView | Group)[] = [],
): OutsideCard[] {
  const zones: [OutsideZone, (GroupView | Group)[]][] = [
    ['graveyard', graveyard],
    ['exile', exile],
    ['command', command],
    ['companion', outsideGame],
  ];
  return ids.flatMap((id) => {
    for (const [zone, groups] of zones) {
      const group = groups.find((g) => g.id === id);
      if (group) return [{ group, zone }];
    }
    return [];
  });
}

import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';

/** The zones a card can be cast from outside the hand, with the name the table shows. */
export type OutsideZone = 'graveyard' | 'exile' | 'command' | 'companion';

export const ZONE_NAME: Record<OutsideZone, string> = {
  graveyard: 'Graveyard',
  exile: 'Exile',
  command: 'Command',
  companion: 'Companion',
};

/** A card outside the hand that its player has a way to cast, and the zone it is in. */
export interface OutsideCard {
  group: GroupView | Group;
  zone: OutsideZone;
}

/**
 * Finds the groups that `ids` names in the graveyard of the seat, in exile, in the command
 * zone and among the companions outside the game, in the order of `ids`. An id that names no group there is left out.
 */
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

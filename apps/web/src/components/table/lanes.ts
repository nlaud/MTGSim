import type { CardDetail } from '../../generated/CardDetail';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import { getGroupCardInfo } from './types';

export type Lane = 'creatures' | 'lands' | 'others';

/**
 * The lane a permanent stands in, from what it is now (rule 613.1d): a permanent that is a
 * creature is in the creature lane, whatever its card says, and it goes back to its own row
 * when it stops being one. A land that is also a creature stands with the creatures.
 */
export function laneOf(
  group: GroupView | Group,
  cardCache: Record<string, CardDetail>,
  tokenArt: Record<string, string | null> = {},
): Lane {
  const info = getGroupCardInfo(group, cardCache, tokenArt);
  if (info.isCreature) return 'creatures';
  if (info.isLand) return 'lands';
  return 'others';
}

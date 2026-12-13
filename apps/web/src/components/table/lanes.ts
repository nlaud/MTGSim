import type { CardDetail } from '../../generated/CardDetail';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import { getGroupCardInfo } from './types';

export type Lane = 'creatures' | 'lands' | 'others';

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

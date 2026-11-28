import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import { formatQty } from '../cardStackUtils';

/**
 * What tells a pile apart from the other piles of a legendary permanent with the same name:
 * its power and toughness, whether it is tapped, its counters and damage, and its size.
 */
export function legendPileDetail(group: GroupView | Group): string {
  const state = group.state;
  const parts: string[] = [];
  if ('effectivePower' in state && state.effectivePower !== null) {
    parts.push(`${state.effectivePower.toString()}/${(state.effectiveToughness ?? 0).toString()}`);
  }
  if (state.tapped) parts.push('tapped');
  const counters: [string, string | undefined][] = [
    ['+1/+1', state.counters.p1P1],
    ['-1/-1', state.counters.m1M1],
    ['loyalty', state.counters.loyalty],
    ['shield', state.counters.shield],
    ['stun', state.counters.stun],
  ];
  for (const [label, count] of counters) {
    if (count !== undefined) parts.push(`${formatQty(count)} ${label}`);
  }
  if (state.markedDamage > 0) parts.push(`${state.markedDamage.toString()} damage`);
  if (group.qty !== '1') parts.push(`pile of ${formatQty(group.qty)}, one stays`);
  return parts.join(', ');
}

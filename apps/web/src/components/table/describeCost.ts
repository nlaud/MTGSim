import type { Cost } from '../../generated/Cost';
import { formatManaCost } from './manaCost';

export function describeCost(cost: Cost[]): string {
  return cost
    .map((c) => {
      if (typeof c === 'object' && 'mana' in c) return formatManaCost(c.mana);
      if (typeof c === 'object' && 'payLife' in c && typeof c.payLife === 'object') {
        return 'fixed' in c.payLife ? `${c.payLife.fixed} life` : 'life';
      }
      return '';
    })
    .filter((text) => text !== '')
    .join(' ');
}

import type { Cost } from '../../generated/Cost';
import { formatManaCost } from './manaCost';

/** Says what a mana or life cost asks for, such as "{2}{B}" or "2 life". */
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

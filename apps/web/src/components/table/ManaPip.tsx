import type { ManaColor } from '../../generated/ManaColor';
import { MANA_COLOR_LETTER } from './manaColors';

export function ManaPip({ color }: { color: ManaColor }) {
  return (
    <span className={`mana-pip mana-pip-${color}`} aria-hidden="true">
      {MANA_COLOR_LETTER[color]}
    </span>
  );
}

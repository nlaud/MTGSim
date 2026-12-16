import type { ManaColor } from '../../generated/ManaColor';
import { ManaPip } from './ManaPip';
import { MANA_COLOR_NAME } from './manaColors';

export function ChosenColors({ colors }: { colors: readonly ManaColor[] }) {
  const names = colors.map((color) => MANA_COLOR_NAME[color]).join(' and ');
  const label = `Chosen ${colors.length === 1 ? 'color' : 'colors'}: ${names}`;
  return (
    <span className="chosen-colors" role="img" aria-label={label} title={label}>
      {colors.map((color) => (
        <ManaPip key={color} color={color} />
      ))}
    </span>
  );
}

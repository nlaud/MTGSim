import type { CardDetail } from '../../generated/CardDetail';
import type { CommanderView } from '../../generated/CommanderView';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import type { Qty } from '../../generated/Qty';

/** The combat damage from one commander at which a chip turns to a warning. */
export const COMMANDER_DAMAGE_WARN = 10n;

/** How close to the limit one commander's damage to a seat is. */
export type DamageLevel = 'none' | 'warn' | 'lethal';

/** The level of an amount of commander damage: a warning from 10, lethal at the limit. */
export function damageLevel(damage: Qty, limit: Qty | null): DamageLevel {
  const amount = BigInt(damage);
  if (limit !== null && amount >= BigInt(limit)) return 'lethal';
  return amount >= COMMANDER_DAMAGE_WARN ? 'warn' : 'none';
}

/** One chip of the commander damage a seat has taken. */
export interface DamageChip {
  /** The commander that dealt the damage. */
  commander: number;
  /** The seat of the player that owns that commander. */
  from: number;
  /** The card name when the owner has more than one commander, so the chips tell apart. */
  cardName: string | null;
  damage: Qty;
  level: DamageLevel;
}

/**
 * The chips for the combat damage that commanders dealt to a seat, the commanders that dealt
 * none left out (rule 903.10a).
 */
export function damageChips(
  commanders: readonly CommanderView[],
  seat: number,
  limit: Qty | null,
  cardCache: Record<string, CardDetail>,
): DamageChip[] {
  const chips: DamageChip[] = [];
  for (const c of commanders) {
    const damage = c.damageTaken[seat] ?? '0';
    if (BigInt(damage) <= 0n) continue;
    const partners = commanders.filter((o) => o.owner === c.owner).length > 1;
    chips.push({
      commander: c.commander,
      from: c.owner,
      cardName: partners ? (cardCache[c.cardId]?.name ?? null) : null,
      damage,
      level: damageLevel(damage, limit),
    });
  }
  return chips;
}

/** One commander of a seat, with its card in the command zone when it is there. */
export interface CommanderSlot {
  commander: CommanderView;
  /** The card in the command zone, or null while the commander is elsewhere. */
  group: GroupView | Group | null;
}

/** The commanders a seat owns, each with its card if it is in the command zone now. */
export function commanderSlots(
  commanders: readonly CommanderView[],
  command: readonly (GroupView | Group)[],
  seat: number,
): CommanderSlot[] {
  return commanders
    .filter((c) => c.owner === seat)
    .map((commander) => ({
      commander,
      group: command.find((g) => g.state.commander === commander.commander) ?? null,
    }));
}

/** The tax of a commander as a number of extra generic mana. */
export function taxOf(commander: CommanderView): number {
  return Number(commander.tax);
}

/** The emblems a seat owns: tokens named Emblem in the command zone (rule 114). */
export function seatEmblems(
  command: readonly (GroupView | Group)[],
  seat: number,
): (GroupView | Group)[] {
  return command.filter(
    (g) =>
      g.state.owner === seat &&
      g.state.kind?.kind === 'token' &&
      g.state.kind.value.name === 'Emblem',
  );
}

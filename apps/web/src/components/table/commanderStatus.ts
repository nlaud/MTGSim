import { RING_EMBLEM_NAME } from './ringEmblem';
import type { CardDetail } from '../../generated/CardDetail';
import type { CommanderView } from '../../generated/CommanderView';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import type { Qty } from '../../generated/Qty';

export const COMMANDER_DAMAGE_WARN = 10n;

export type DamageLevel = 'none' | 'warn' | 'lethal';

export function damageLevel(damage: Qty, limit: Qty | null): DamageLevel {
  const amount = BigInt(damage);
  if (limit !== null && amount >= BigInt(limit)) return 'lethal';
  return amount >= COMMANDER_DAMAGE_WARN ? 'warn' : 'none';
}

export interface DamageChip {
  commander: number;
  from: number;
  cardName: string | null;
  damage: Qty;
  level: DamageLevel;
}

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

export interface CommanderSlot {
  commander: CommanderView;
  group: GroupView | Group | null;
}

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

export function taxOf(commander: CommanderView): number {
  return Number(commander.tax);
}

export function seatEmblems(
  command: readonly (GroupView | Group)[],
  seat: number,
): (GroupView | Group)[] {
  return command.filter(
    (g) =>
      g.state.owner === seat &&
      g.state.kind?.kind === 'token' &&
      (g.state.kind.value.name === 'Emblem' || g.state.kind.value.name === RING_EMBLEM_NAME),
  );
}

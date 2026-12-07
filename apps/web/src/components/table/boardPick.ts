import type { AttackTarget } from '../../generated/AttackTarget';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { GroupId } from '../../generated/GroupId';
import type { Qty } from '../../generated/Qty';
import { formatQty } from '../cardStackUtils';
import { describeFilter } from './targetPrompt';

/**
 * A question whose answer is permanents on the battlefield, which the player picks by
 * clicking them on the table: what a permanent enters as a copy of, which legendary
 * permanent stays, and the permanents a cost sacrifices or taps to crew.
 */
export type BoardPick =
  | { kind: 'copy'; candidates: GroupId[] }
  | { kind: 'damageSource'; candidates: GroupId[] }
  | { kind: 'legend'; candidates: GroupId[]; name: string }
  | { kind: 'attachment'; candidates: GroupId[] }
  | { kind: 'attackTarget'; candidates: GroupId[]; seats: number[] }
  | { kind: 'room'; candidates: GroupId[]; dungeon: GroupId; rooms: number[] }
  | { kind: 'replacement'; candidates: GroupId[]; optionOf: Map<GroupId, number> }
  | { kind: 'sacrifice'; candidates: GroupId[]; max: Map<GroupId, Qty>; count: Qty; what: string }
  | {
      kind: 'crew';
      candidates: GroupId[];
      max: Map<GroupId, Qty>;
      powerOf: Map<GroupId, number>;
      power: number;
    };

/** The permanents picked so far, each pile with how many of its objects. */
export type Picked = ReadonlyMap<GroupId, Qty>;

/** The pick a request asks for, or `null` when it is not answered on the board. */
export function boardPickOf(request: DecisionRequest | null | undefined): BoardPick | null {
  switch (request?.kind) {
    case 'chooseCopy':
      return { kind: 'copy', candidates: request.candidates };
    case 'chooseDamageSource':
      return { kind: 'damageSource', candidates: request.options };
    case 'chooseLegend':
      return { kind: 'legend', candidates: request.options, name: request.name };
    case 'chooseAttachment':
      return { kind: 'attachment', candidates: request.options };
    case 'chooseAttackTarget':
      // The players are picked on their own panels, the planeswalkers and battles on the table.
      return {
        kind: 'attackTarget',
        candidates: request.options.flatMap((o) => (o.kind === 'player' ? [] : [o.value])),
        seats: request.options.flatMap((o) => (o.kind === 'player' ? [o.value] : [])),
      };
    case 'chooseRoom':
      // The rooms are on the dungeon card, not battlefield permanents, so nothing is a candidate.
      return { kind: 'room', candidates: [], dungeon: request.dungeon, rooms: request.options };
    case 'chooseReplacement': {
      // The effects are picked by clicking their sources on the table (rule 616.1). A source with
      // no tile, or one source that has two of the effects, is listed in a dialog instead.
      const sources = request.options.map((option) => option.source);
      const tiles = sources.filter((source): source is GroupId => source != null);
      if (tiles.length !== sources.length || new Set(tiles).size !== tiles.length) return null;
      return {
        kind: 'replacement',
        candidates: tiles,
        optionOf: new Map(tiles.map((id, index) => [id, index])),
      };
    }
    case 'chooseSacrifice':
      return {
        kind: 'sacrifice',
        candidates: request.options.map(([id]) => id),
        max: new Map(request.options),
        count: request.count,
        what: describeFilter(request.filter),
      };
    case 'chooseCrew':
      return {
        kind: 'crew',
        candidates: request.options.map(([id]) => id),
        max: new Map(request.options.map(([id, qty]) => [id, qty])),
        powerOf: new Map(request.options.map(([id, , power]) => [id, power])),
        power: request.power,
      };
    default:
      return null;
  }
}

/**
 * The generic mana the declared attackers cost in all: each creature pays what attacking its
 * defender asks (rules 508.1h to 508.1j).
 */
export function attackCostOf(
  costs: readonly (readonly [AttackTarget, number])[],
  attacks: ReadonlyMap<GroupId, { qty: Qty; defender: AttackTarget }>,
): number {
  let total = 0;
  for (const { qty, defender } of attacks.values()) {
    const each = costs.find(([target]) => sameTarget(target, defender))?.[1] ?? 0;
    total += each * Number(qty);
  }
  return total;
}

const sameTarget = (a: AttackTarget, b: AttackTarget): boolean =>
  a.kind === b.kind && a.value === b.value;

const sum = (picked: Picked, weight: (id: GroupId) => bigint = () => 1n): bigint =>
  [...picked].reduce((total, [id, qty]) => total + BigInt(qty) * weight(id), 0n);

/** The total power of the creatures picked to crew. */
export function crewPower(pick: Extract<BoardPick, { kind: 'crew' }>, picked: Picked): bigint {
  return sum(picked, (id) => BigInt(pick.powerOf.get(id) ?? 0));
}

/** Whether the picked permanents answer the question: the exact count, or enough power. */
export function pickReady(pick: BoardPick, picked: Picked): boolean {
  if (pick.kind === 'sacrifice') return sum(picked) === BigInt(pick.count);
  if (pick.kind === 'crew') return crewPower(pick, picked) >= BigInt(pick.power);
  return false;
}

/**
 * How many objects of a pile to pick by default when it is clicked: what the cost still
 * needs, at most the whole pile.
 */
export function defaultPileQty(pick: BoardPick, picked: Picked, id: GroupId): bigint {
  const max = BigInt(
    pick.kind === 'sacrifice' || pick.kind === 'crew' ? (pick.max.get(id) ?? '1') : '1',
  );
  let wanted = 1n;
  if (pick.kind === 'sacrifice') wanted = BigInt(pick.count) - sum(picked);
  if (pick.kind === 'crew') {
    const each = BigInt(pick.powerOf.get(id) ?? 0);
    const missing = BigInt(pick.power) - crewPower(pick, picked);
    wanted = each > 0n ? (missing + each - 1n) / each : 1n;
  }
  if (wanted < 1n) wanted = 1n;
  return wanted < max ? wanted : max;
}

/** What the table asks while the player picks, for the status line. */
export function pickStatus(pick: BoardPick, picked: Picked, sourceName = ''): string {
  switch (pick.kind) {
    case 'copy':
      return `Choose a permanent for ${sourceName || 'it'} to copy`;
    case 'attachment':
      return 'Choose what the Aura enchants';
    case 'attackTarget':
      return 'Choose a player or permanent for the creature to attack';
    case 'room':
      return 'Choose the next room of the dungeon';
    case 'damageSource':
      return `Choose a source of damage for ${sourceName || 'it'}: click a permanent or a spell`;
    case 'replacement':
      return 'Several effects apply to this event: click the permanent whose effect applies first';
    case 'legend':
      return `Legend rule: choose the ${pick.name} to keep`;
    case 'sacrifice':
      return `Sacrifice ${formatQty(pick.count)}: ${pick.what} (${formatQty(sum(picked).toString())}/${formatQty(pick.count)} chosen)`;
    case 'crew':
      return `Crew ${pick.power.toString()}: tap creatures with power ${pick.power.toString()} or more (${formatQty(crewPower(pick, picked).toString())} chosen)`;
  }
}

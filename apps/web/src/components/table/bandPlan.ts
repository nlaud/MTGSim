import type { AttackTarget } from '../../generated/AttackTarget';
import type { BandRule } from '../../generated/BandRule';
import type { GroupId } from '../../generated/GroupId';
import type { Qty } from '../../generated/Qty';
import type { PendingPart } from './types';

export type PendingAttacks = ReadonlyMap<GroupId, { qty: Qty; defender: AttackTarget }>;
export type PendingBand = ReadonlyMap<GroupId, bigint>;

interface Pile {
  id: GroupId;
  qty: Qty;
}

const sizeOf = (band: PendingBand) => [...band.values()].reduce((sum, n) => sum + n, 0n);

const sameTarget = (a: AttackTarget, b: AttackTarget) => a.kind === b.kind && a.value === b.value;

function mostUnder(rule: BandRule, band: PendingBand, id: GroupId, free: bigint): bigint {
  const members = [...band.keys()];
  const known = (member: GroupId) => rule.starters.includes(member) || rule.others.includes(member);
  if (!known(id) || !members.every(known)) return 0n;
  if (rule.starters.includes(id)) return free;
  if (!members.some((member) => rule.starters.includes(member))) return 0n;
  if (rule.mostOthers === null) return free;
  const others = [...band]
    .filter(([member]) => !rule.starters.includes(member))
    .reduce((sum, [, n]) => sum + n, 0n);
  const left = BigInt(rule.mostOthers) - others;
  return left < free ? left : free;
}

function isLegal(rules: readonly BandRule[], band: PendingBand): boolean {
  if (sizeOf(band) < 2n) return false;
  return rules.some((rule) => {
    const others = [...band].filter(([id]) => !rule.starters.includes(id));
    if (others.length === band.size || others.some(([id]) => !rule.others.includes(id))) {
      return false;
    }
    const count = others.reduce((sum, [, n]) => sum + n, 0n);
    return rule.mostOthers === null || count <= BigInt(rule.mostOthers);
  });
}

export const bandedCopies = (bands: readonly PendingBand[], id: GroupId): bigint =>
  bands.reduce((sum, band) => sum + (band.get(id) ?? 0n), 0n);

export function mostToJoin(
  rules: readonly BandRule[],
  bands: readonly PendingBand[],
  index: number,
  attacks: PendingAttacks,
  pile: Pile,
): bigint {
  const band = bands[index];
  const first = band?.keys().next().value;
  if (!band || first === undefined) return 0n;
  const target = attacks.get(first)?.defender;
  const own = attacks.get(pile.id)?.defender;
  if (!target || (own && !sameTarget(own, target))) return 0n;
  const free = BigInt(pile.qty) - bandedCopies(bands, pile.id);
  return rules.reduce((most, rule) => {
    const n = mostUnder(rule, band, pile.id, free);
    return n > most ? n : most;
  }, 0n);
}

export function startBand(
  rules: readonly BandRule[],
  bands: readonly PendingBand[],
  attacks: PendingAttacks,
  id: GroupId,
): PendingBand[] {
  const attack = attacks.get(id);
  const free = attack ? BigInt(attack.qty) - bandedCopies(bands, id) : 0n;
  if (free <= 0n) return [...bands];
  const starts = rules.some((rule) => rule.starters.includes(id));
  return [...bands, new Map([[id, starts ? free : 1n]])];
}

export function joinBand(
  bands: readonly PendingBand[],
  index: number,
  attacks: PendingAttacks,
  id: GroupId,
  count: bigint,
): { bands: PendingBand[]; attacks: PendingAttacks } {
  const band = bands[index];
  const first = band?.keys().next().value;
  const defender = first === undefined ? undefined : attacks.get(first)?.defender;
  if (!band || !defender) return { bands: [...bands], attacks };
  const joined = new Map(band).set(id, (band.get(id) ?? 0n) + count);
  const next = bands.map((b, i) => (i === index ? joined : b));
  const banded = bandedCopies(next, id);
  const attacking = BigInt(attacks.get(id)?.qty ?? '0');
  if (banded <= attacking) return { bands: next, attacks };
  return {
    bands: next,
    attacks: new Map(attacks).set(id, { qty: banded.toString(), defender }),
  };
}

export function leaveBand(
  bands: readonly PendingBand[],
  index: number,
  id: GroupId,
): PendingBand[] {
  return bands.map((band, i) => {
    if (i !== index) return band;
    const rest = new Map(band);
    rest.delete(id);
    return rest;
  });
}

export function legalBands(
  rules: readonly BandRule[],
  bands: readonly PendingBand[],
  without?: GroupId,
): PendingBand[] {
  return bands
    .map((band) => new Map([...band].filter(([id]) => id !== without)))
    .filter((band) => isLegal(rules, band));
}

export const bandPartKey = (index: number) => `band-${index.toString()}`;

export function bandOfPart(part: PendingPart | undefined): number | null {
  const match = part ? /^band-(\d+)$/.exec(part.key) : null;
  return match?.[1] === undefined ? null : Number(match[1]);
}

export function attackParts(
  attacks: PendingAttacks,
  bands: readonly PendingBand[],
): Map<GroupId, PendingPart[]> {
  const parts = new Map<GroupId, PendingPart[]>();
  for (const [id, attack] of attacks) {
    const rest = BigInt(attack.qty) - bandedCopies(bands, id);
    parts.set(id, [
      ...(rest > 0n
        ? [{ key: 'attack', qty: rest.toString(), role: 'attack' } satisfies PendingPart]
        : []),
      ...bands.flatMap((band, i): PendingPart[] => {
        const count = band.get(id);
        return count ? [{ key: bandPartKey(i), qty: count.toString(), role: 'attack' }] : [];
      }),
    ]);
  }
  return parts;
}

export function toAttackDecision(attacks: PendingAttacks, bands: readonly PendingBand[]) {
  const list: [GroupId, Qty, AttackTarget][] = [];
  const members: number[][] = bands.map(() => []);
  for (const [id, parts] of attackParts(attacks, bands)) {
    const defender = attacks.get(id)?.defender;
    if (!defender) continue;
    for (const part of parts) {
      const band = bandOfPart(part);
      if (band !== null) members[band]?.push(list.length);
      list.push([id, part.qty, defender]);
    }
  }
  return { attacks: list, bands: members };
}

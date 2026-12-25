import type { AttackTarget } from '../../generated/AttackTarget';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { Filter } from '../../generated/Filter';
import type { Group } from '../../generated/Group';
import type { Gift } from '../../generated/Gift';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { KeywordId } from '../../generated/KeywordId';
import type { PermanentPickPurpose } from '../../generated/PermanentPickPurpose';
import type { Qty } from '../../generated/Qty';
import { formatQty } from '../cardStackUtils';
import { describeGift } from './describeCost';
import { KEYWORD_NAMES } from './keywordNames';
import { formatManaCost } from './manaCost';
import { describeSticker } from './stickerText';
import { describeFilter } from './targetPrompt';

const PARTY_TYPES = ['Cleric', 'Rogue', 'Warrior', 'Wizard'] as const;

function partySlotMask(subtypes: readonly string[]): number {
  if (subtypes.length === 0) return 0b1111;
  if (subtypes.some((s) => s === 'Every creature type')) return 0b1111;
  let mask = 0;
  for (let i = 0; i < PARTY_TYPES.length; i++) {
    const type = PARTY_TYPES[i];
    if (type && subtypes.some((s) => s.toLowerCase() === type.toLowerCase())) {
      mask |= 1 << i;
    }
  }
  return mask;
}

function maxPartyAssign(masks: readonly number[], idx = 0, used = 0): number {
  if (idx >= masks.length) return 0;
  const mask = masks[idx] ?? 0;
  let best = maxPartyAssign(masks, idx + 1, used);
  for (let slot = 0; slot < 4; slot++) {
    const bit = 1 << slot;
    if ((mask & bit) !== 0 && (used & bit) === 0) {
      const score = 1 + maxPartyAssign(masks, idx + 1, used | bit);
      if (score > best) best = score;
    }
  }
  return best;
}

export type BoardPick =
  | { kind: 'copy'; candidates: GroupId[]; optional: boolean }
  | { kind: 'behold'; candidates: GroupId[]; quality: string; orPay: string | null }
  | {
      kind: 'proliferate';
      candidates: GroupId[];
      max: ReadonlyMap<GroupId, Qty>;
      players: number[];
    }
  | { kind: 'permanent'; candidates: GroupId[]; purpose: PermanentPickPurpose }
  | {
      kind: 'player';
      candidates: GroupId[];
      seats: number[];
      assists: boolean;
      gift: Gift | null;
      alone: number | null;
    }
  | { kind: 'timeTravel'; candidates: GroupId[] }
  | { kind: 'exert'; candidates: GroupId[]; max: Map<GroupId, Qty> }
  | { kind: 'damageSource'; candidates: GroupId[] }
  | { kind: 'legend'; candidates: GroupId[]; name: string }
  | { kind: 'attachment'; candidates: GroupId[]; optional: boolean }
  | { kind: 'attackTarget'; candidates: GroupId[]; seats: number[] }
  | { kind: 'room'; candidates: GroupId[]; dungeon: GroupId; rooms: number[] }
  | { kind: 'door'; candidates: GroupId[]; room: GroupId; doors: number[]; unlock: boolean }
  | { kind: 'replacement'; candidates: GroupId[]; optionOf: Map<GroupId, number> }
  | { kind: 'sticker'; candidates: GroupId[]; what: string }
  | { kind: 'sacrifice'; candidates: GroupId[]; max: Map<GroupId, Qty>; count: Qty; what: string }
  | { kind: 'devour'; candidates: GroupId[]; max: Map<GroupId, Qty>; what: string }
  | {
      kind: 'materials';
      candidates: GroupId[];
      max: Map<GroupId, Qty>;
      atLeast: number;
      count: Qty;
      what: string;
    }
  | {
      kind: 'crew';
      keyword: KeywordId;
      candidates: GroupId[];
      max: Map<GroupId, Qty>;
      powerOf: Map<GroupId, number>;
      power: number;
    }
  | {
      kind: 'waterbend';
      candidates: GroupId[];
      max: Map<GroupId, Qty>;
      generic: number;
    }
  | {
      kind: 'party';
      candidates: GroupId[];
      max: Map<GroupId, Qty>;
      slotMasks: Map<GroupId, number>;
    }
  | {
      kind: 'sector';
      candidates: GroupId[];
      counts: Map<GroupId, number>;
    };

export type Picked = ReadonlyMap<GroupId, Qty>;

function pileSizes(
  ids: readonly GroupId[],
  battlefield: readonly (GroupView | Group)[],
): Map<GroupId, Qty> {
  const byId = new Map(battlefield.map((g) => [g.id, g.qty]));
  return new Map(ids.map((id) => [id, byId.get(id) ?? '1']));
}

export function boardPickOf(
  request: DecisionRequest | null | undefined,
  battlefield: readonly (GroupView | Group)[] = [],
): BoardPick | null {
  switch (request?.kind) {
    case 'chooseCopy':
      return { kind: 'copy', candidates: request.candidates, optional: request.optional };
    case 'chooseBehold': {
      const onBattlefield = new Set(battlefield.map((g) => g.id));
      return {
        kind: 'behold',
        candidates: request.options.filter((id) => onBattlefield.has(id)),
        quality: request.quality,
        orPay: request.orPay ? formatManaCost(request.orPay) : null,
      };
    }
    case 'chooseProliferate':
      return {
        kind: 'proliferate',
        candidates: request.permanentOptions.map(([id]) => id),
        max: new Map(request.permanentOptions),
        players: request.playerOptions,
      };
    case 'choosePermanent':
      return {
        kind: 'permanent',
        candidates: request.options,
        purpose: request.purpose,
      };
    case 'chooseTimeTravel':
      return {
        kind: 'timeTravel',
        candidates: request.options.flatMap(([id, inExile]) => (inExile ? [] : [id])),
      };
    case 'choosePlayer':
      return {
        kind: 'player',
        candidates: [],
        seats: request.assists
          ? request.options.filter((seat) => seat !== request.seat)
          : request.options,
        assists: request.assists,
        gift: request.gift,
        alone: request.assists && request.options.includes(request.seat) ? request.seat : null,
      };
    case 'chooseExert':
      return {
        kind: 'exert',
        candidates: request.options,
        max: pileSizes(request.options, battlefield),
      };
    case 'chooseDamageSource':
      return { kind: 'damageSource', candidates: request.options };
    case 'chooseLegend':
      return { kind: 'legend', candidates: request.options, name: request.name };
    case 'chooseAttachment':
      return { kind: 'attachment', candidates: request.options, optional: request.optional };
    case 'chooseAttackTarget':
      return {
        kind: 'attackTarget',
        candidates: request.options.flatMap((o) => (o.kind === 'player' ? [] : [o.value])),
        seats: request.options.flatMap((o) => (o.kind === 'player' ? [o.value] : [])),
      };
    case 'chooseRoom':
      return { kind: 'room', candidates: [], dungeon: request.dungeon, rooms: request.options };
    case 'chooseDoor':
      return {
        kind: 'door',
        candidates: [],
        room: request.groupId,
        doors: request.doors,
        unlock: request.unlock,
      };
    case 'chooseReplacement': {
      const sources = request.options.map((option) => option.source);
      const tiles = sources.filter((source): source is GroupId => source != null);
      if (tiles.length !== sources.length || new Set(tiles).size !== tiles.length) return null;
      return {
        kind: 'replacement',
        candidates: tiles,
        optionOf: new Map(tiles.map((id, index) => [id, index])),
      };
    }
    case 'chooseStickerTarget':
      return {
        kind: 'sticker',
        candidates: request.candidates,
        what: describeSticker(request.sticker),
      };
    case 'chooseSacrifice':
      if (request.materialsAtLeast !== null) {
        return {
          kind: 'materials',
          candidates: request.options.map(([id]) => id),
          max: new Map(request.options),
          atLeast: request.materialsAtLeast,
          count: request.count,
          what: describeMaterials(request.filter),
        };
      }
      if (request.upTo) {
        return {
          kind: 'devour',
          candidates: request.options.map(([id]) => id),
          max: new Map(request.options),
          what: describeFilter(request.filter),
        };
      }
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
        keyword: request.keyword,
        candidates: request.options.map(([id]) => id),
        max: new Map(request.options.map(([id, qty]) => [id, qty])),
        powerOf: new Map(request.options.map(([id, , power]) => [id, power])),
        power: request.power,
      };
    case 'chooseWaterbend':
      return {
        kind: 'waterbend',
        candidates: request.options.map(([id]) => id),
        max: new Map(request.options),
        generic: request.cost.generic,
      };
    case 'chooseParty': {
      const byId = new Map(battlefield.map((g) => [g.id, g]));
      return {
        kind: 'party',
        candidates: request.options,
        max: pileSizes(request.options, battlefield),
        slotMasks: new Map(
          request.options.map((id) => {
            const g = byId.get(id);
            const subtypes = g && 'subtypes' in g.state ? g.state.subtypes : [];
            return [id, partySlotMask(subtypes)];
          }),
        ),
      };
    }
    case 'chooseSector':
      return {
        kind: 'sector',
        candidates: request.creatures.map(([id]) => id),
        counts: new Map(request.creatures),
      };
    default:
      return null;
  }
}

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

export function crewPower(pick: Extract<BoardPick, { kind: 'crew' }>, picked: Picked): bigint {
  return sum(picked, (id) => BigInt(pick.powerOf.get(id) ?? 0));
}

export function canAddPartyMember(
  pick: Extract<BoardPick, { kind: 'party' }>,
  picked: Picked,
  id: GroupId,
): boolean {
  const current = BigInt(picked.get(id) ?? '0');
  const max = BigInt(pick.max.get(id) ?? '1');
  if (current >= max) return false;
  const masks: number[] = [];
  for (const [gid, qty] of picked) {
    const mask = pick.slotMasks.get(gid) ?? 0;
    const count = Number(qty);
    for (let i = 0; i < count; i++) masks.push(mask);
  }
  if (masks.length >= 4) return false;
  masks.push(pick.slotMasks.get(id) ?? 0);
  return maxPartyAssign(masks) === masks.length;
}

function describeMaterials(filter: Filter): string {
  const isAnything = typeof filter === 'object' && 'and' in filter && filter.and.length === 0;
  return isAnything ? 'permanent' : describeFilter(filter);
}

export function pickReady(pick: BoardPick, picked: Picked): boolean {
  if (pick.kind === 'sacrifice') return sum(picked) === BigInt(pick.count);
  if (pick.kind === 'crew') {
    return picked.size > 0 && crewPower(pick, picked) >= BigInt(pick.power);
  }
  if (pick.kind === 'materials') {
    const chosen = sum(picked);
    return chosen > 0n && chosen >= BigInt(pick.atLeast) && chosen <= BigInt(pick.count);
  }
  if (pick.kind === 'waterbend') return sum(picked) <= BigInt(pick.generic);
  if (pick.kind === 'party' || pick.kind === 'proliferate' || pick.kind === 'timeTravel') {
    return true;
  }
  if (pick.kind === 'exert' || pick.kind === 'devour') return picked.size > 0;
  if (pick.kind === 'sector') return pick.candidates.every((id) => picked.has(id));
  return false;
}

export function mostOfPile(
  pick: Extract<BoardPick, { max: ReadonlyMap<GroupId, Qty> }>,
  picked: Picked,
  id: GroupId,
): bigint {
  const held = BigInt(pick.max.get(id) ?? '1');
  if (pick.kind !== 'sacrifice') return held;
  const missing = BigInt(pick.count) - sum(picked);
  if (missing < 1n) return 1n;
  return missing < held ? missing : held;
}

export function defaultPileQty(pick: BoardPick, picked: Picked, id: GroupId): bigint {
  const max = BigInt(
    pick.kind === 'sacrifice' ||
      pick.kind === 'devour' ||
      pick.kind === 'materials' ||
      pick.kind === 'crew' ||
      pick.kind === 'waterbend' ||
      pick.kind === 'exert' ||
      pick.kind === 'proliferate'
      ? (pick.max.get(id) ?? '1')
      : '1',
  );
  let wanted = pick.kind === 'exert' || pick.kind === 'proliferate' ? max : 1n;
  if (pick.kind === 'sacrifice') wanted = BigInt(pick.count) - sum(picked);
  if (pick.kind === 'crew') {
    const each = BigInt(pick.powerOf.get(id) ?? 0);
    const missing = BigInt(pick.power) - crewPower(pick, picked);
    wanted = each > 0n ? (missing + each - 1n) / each : 1n;
  }
  if (pick.kind === 'waterbend') {
    wanted = BigInt(pick.generic) - sum(picked);
  }
  if (wanted < 1n) wanted = 1n;
  return wanted < max ? wanted : max;
}

function crewStatus(pick: Extract<BoardPick, { kind: 'crew' }>, chosen: string): string {
  if (pick.keyword === 'station') {
    return `Station: tap another creature you control. Its power is the number of charge counters (${chosen} so far)`;
  }
  const power = pick.power.toString();
  return `${KEYWORD_NAMES[pick.keyword]} ${power}: tap creatures with total power ${power} or more (${chosen} so far)`;
}

export function pickStatus(
  pick: BoardPick,
  picked: Picked,
  sourceName = '',
  pickedPlayers = 0,
): string {
  switch (pick.kind) {
    case 'copy':
      return pick.optional
        ? `Choose a permanent for ${sourceName || 'it'} to copy`
        : `Choose a permanent for ${sourceName || 'it'}`;
    case 'attachment':
      return 'Choose what the Aura enchants';
    case 'behold':
      return `Behold a ${pick.quality}: click a ${pick.quality} you control or a ${pick.quality} card in your hand`;
    case 'proliferate':
      return `Proliferate: click permanents and players with counters (${formatQty((sum(picked) + BigInt(pickedPlayers)).toString())} chosen)`;
    case 'permanent':
      switch (pick.purpose.kind) {
        case 'populate':
          return 'Populate: click a creature token you control to copy';
        case 'exploit':
          return 'Exploit: click a creature you control to sacrifice, or decline';
        case 'enlist':
          return `${sourceName || 'Enlist'}: click an untapped creature to tap for its power, or decline`;
        case 'encode':
          return `${sourceName || 'Cipher'}: click the creature to encode it on, or decline`;
        case 'bolster':
          return `Bolster ${pick.purpose.count.toString()}: click a creature with the least toughness`;
        case 'amass':
          return `Amass ${pick.purpose.subtype}s ${pick.purpose.count.toString()}: click an Army creature you control`;
        case 'explore':
          return 'Explore: click the creature that explores first';
        case 'connive':
          return 'Connive: click the creature that connives first';
        case 'ringBearer':
          return 'The Ring tempts you: click a creature you control to be your Ring-bearer';
        case 'champion':
          return `${sourceName || 'Champion'}: click the permanent to exile until it leaves the battlefield`;
        case 'soulbond':
          return `${sourceName || 'Soulbond'}: click the unpaired creature to pair it with`;
        case 'umbraArmor':
          return `${sourceName || 'The creature'} would be destroyed: click the Aura with umbra armor that is destroyed instead`;
        case 'forageFood':
          return 'Forage: click a Food you control to sacrifice';
        case 'offering':
          return 'Offering: click the permanent to sacrifice. Its mana cost lowers the cost of the spell';
        case 'emerge':
          return 'Emerge: click the permanent to sacrifice. Its mana value lowers the cost of the spell';
        case 'harmonize':
          return `Harmonize: click an untapped creature you control to tap. Its power lowers the cost of the spell${pick.purpose.mayDecline ? ', or decline' : ''}`;
        case 'returnToHand':
          return pick.purpose.count === 1
            ? `${sourceName || 'The effect'}: click a permanent to return to its owner's hand`
            : `${sourceName || 'The cost'}: click ${pick.purpose.count.toString()} permanents to return to their owner's hand`;
        case 'putCounters':
          return `${sourceName || 'The effect'}: click the permanent to put the counters on`;
        case 'exile':
          return `${sourceName || 'The effect'}: click the permanent to exile`;
        case 'affect':
          return `${sourceName || 'The effect'}: click the permanent it affects`;
        case 'blight':
          return `Blight ${pick.purpose.count.toString()}: click a creature you control to put ${pick.purpose.count === 1 ? 'a -1/-1 counter' : `${pick.purpose.count.toString()} -1/-1 counters`} on it`;
        case 'tap':
          return `${sourceName || 'The cost'}: click ${pick.purpose.count === 1 ? 'an untapped permanent' : `${pick.purpose.count.toString()} untapped permanents`} to tap`;
        case 'jaceToken':
          return `Empower Jace ${pick.purpose.count.toString()}: click a Jace planeswalker token you control`;
      }
    case 'player':
      if (pick.gift !== null) {
        return `Gift for ${sourceName || 'the spell'}: click the opponent who gets ${describeGift(pick.gift)}`;
      }
      return pick.assists
        ? `Assist: click a player who may pay for ${sourceName || 'the spell'}`
        : `Choose a player for ${sourceName || 'it'}: click a seat`;
    case 'timeTravel':
      return `Time travel: click a permanent to add a time counter, click it again to remove one (${formatQty(sum(picked).toString())} changing)`;
    case 'exert':
      return `Exert: click attackers to exert as they attack (${formatQty(sum(picked).toString())} chosen)`;
    case 'attackTarget':
      return 'Choose a player or permanent for the creature to attack';
    case 'room':
      return 'Choose the next room of the dungeon';
    case 'door':
      return `Choose the door of the Room to ${pick.unlock ? 'unlock' : 'lock'}`;
    case 'damageSource':
      return `Choose a source of damage for ${sourceName || 'it'}: click a permanent or a spell`;
    case 'replacement':
      return 'Several effects apply to this event: click the permanent whose effect applies first';
    case 'legend':
      return `Legend rule: choose the ${pick.name} to keep`;
    case 'sticker':
      return `Click the permanent that gets the sticker (${pick.what})`;
    case 'sacrifice':
      return `Sacrifice ${formatQty(pick.count)}: ${pick.what} (${formatQty(sum(picked).toString())}/${formatQty(pick.count)} chosen)`;
    case 'materials': {
      const orCards = pick.atLeast === 0 ? ', or use cards in your graveyard' : '';
      return `${sourceName || 'Craft'}: click each ${pick.what} to exile${orCards} (${formatQty(sum(picked).toString())} chosen)`;
    }
    case 'devour':
      return `${sourceName || 'Devour'}: click each ${pick.what} to devour (${formatQty(sum(picked).toString())} chosen)`;
    case 'crew':
      return crewStatus(pick, formatQty(crewPower(pick, picked).toString()));
    case 'waterbend':
      return `Waterbend: tap up to ${pick.generic.toString()} untapped artifacts or creatures to pay {1} each (${formatQty(sum(picked).toString())}/${pick.generic.toString()} chosen)`;
    case 'party':
      return `Choose your party: click creatures to keep (${formatQty(sum(picked).toString())}/4 chosen)`;
    case 'sector':
      return `Choose sectors: click each creature for Alpha, Beta, or Gamma (${picked.size.toString()}/${pick.candidates.length.toString()} set)`;
  }
}

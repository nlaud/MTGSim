import { describe, expect, it } from 'vitest';
import type { AttackTarget } from '../../generated/AttackTarget';
import type { BandRule } from '../../generated/BandRule';
import {
  attackParts,
  joinBand,
  leaveBand,
  legalBands,
  mostToJoin,
  startBand,
  toAttackDecision,
} from './bandPlan';
import type { PendingAttacks } from './bandPlan';

const seat = (value: number): AttackTarget => ({ kind: 'player', value });
const attacksOf = (...list: [number, string, number?][]): PendingAttacks =>
  new Map(list.map(([id, qty, value = 1]) => [id, { qty, defender: seat(value) }]));

const banding: BandRule[] = [{ starters: [1, 2], others: [3, 4], mostOthers: 1 }];
const quality: BandRule[] = [{ starters: [1], others: [3, 4], mostOthers: null }];

describe('mostToJoin', () => {
  it('lets one creature without banding into a band', () => {
    const attacks = attacksOf([1, '1']);
    const start = startBand(banding, [], attacks, 1);
    expect(mostToJoin(banding, start, 0, attacks, { id: 3, qty: '5' })).toBe(1n);
    expect(mostToJoin(banding, start, 0, attacks, { id: 2, qty: '5' })).toBe(5n);
    const joined = joinBand(start, 0, attacks, 3, 1n);
    expect(mostToJoin(banding, joined.bands, 0, joined.attacks, { id: 4, qty: '1' })).toBe(0n);
    expect(mostToJoin(banding, joined.bands, 0, joined.attacks, { id: 2, qty: '1' })).toBe(1n);
  });

  it('starts from a creature without banding only toward one that has it', () => {
    const attacks = attacksOf([3, '1']);
    const start = startBand(banding, [], attacks, 3);
    expect(mostToJoin(banding, start, 0, attacks, { id: 4, qty: '1' })).toBe(0n);
    expect(mostToJoin(banding, start, 0, attacks, { id: 1, qty: '1' })).toBe(1n);
  });

  it('refuses a creature that attacks another defender', () => {
    const attacks = attacksOf([1, '1', 1], [2, '1', 2]);
    const start = startBand(banding, [], attacks, 1);
    expect(mostToJoin(banding, start, 0, attacks, { id: 2, qty: '1' })).toBe(0n);
  });

  it('sets no limit on creatures of the quality', () => {
    const attacks = attacksOf([1, '1']);
    const start = startBand(quality, [], attacks, 1);
    expect(mostToJoin(quality, start, 0, attacks, { id: 3, qty: '5' })).toBe(5n);
  });
});

describe('the bands of an attack', () => {
  it('splits a pile between its band and the rest of the attack', () => {
    const attacks = attacksOf([1, '1'], [3, '4']);
    const start = startBand(banding, [], attacks, 1);
    const joined = joinBand(start, 0, attacks, 3, 1n);
    expect(attackParts(joined.attacks, joined.bands).get(3)).toEqual([
      { key: 'attack', qty: '3', role: 'attack' },
      { key: 'band-0', qty: '1', role: 'attack' },
    ]);
    expect(toAttackDecision(joined.attacks, joined.bands)).toEqual({
      attacks: [
        [1, '1', seat(1)],
        [3, '3', seat(1)],
        [3, '1', seat(1)],
      ],
      bands: [[0, 2]],
    });
  });

  it('declares a creature that joins a band as an attacker', () => {
    const attacks = attacksOf([1, '1', 2]);
    const joined = joinBand(startBand(banding, [], attacks, 1), 0, attacks, 3, 1n);
    expect(joined.attacks.get(3)).toEqual({ qty: '1', defender: seat(2) });
  });

  it('drops a band that is no longer legal', () => {
    const band = new Map([
      [1, 1n],
      [3, 1n],
    ]);
    expect(legalBands(banding, [band])).toHaveLength(1);
    expect(legalBands(banding, [band], 1)).toEqual([]);
    expect(legalBands(banding, leaveBand([band], 0, 3))).toEqual([]);
    expect(legalBands(banding, [new Map([[1, 2n]])])).toHaveLength(1);
    expect(legalBands(banding, [new Map([[3, 2n]])])).toEqual([]);
  });
});

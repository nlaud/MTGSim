import { describe, expect, it } from 'vitest';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import {
  attackCostOf,
  boardPickOf,
  canAddPartyMember,
  defaultPileQty,
  pickReady,
  pickStatus,
  sectorName,
} from './boardPick';
import { makeGroupView, makeObjectViewState } from './testGroups';

const sacrifice: DecisionRequest = {
  kind: 'chooseSacrifice',
  seat: 0,
  filter: { hasType: 'creature' },
  count: '2',
  options: [
    [1, '5'],
    [2, '1'],
  ],
  cancellable: true,
  sourceName: 'Test Altar',
  text: '',
};

const crew: DecisionRequest = {
  kind: 'chooseCrew',
  seat: 0,
  vehicle: 9,
  power: 5,
  options: [
    [1, '4', 2],
    [2, '1', 1],
  ],
  cancellable: true,
};

describe('boardPickOf', () => {
  it('answers the questions about permanents, players and rooms on the board', () => {
    expect(
      boardPickOf({
        kind: 'chooseCopy',
        seat: 0,
        object: 3,
        candidates: [1, 2],
        optional: true,
        sourceName: '',
        text: '',
      }),
    ).toEqual({ kind: 'copy', candidates: [1, 2], optional: true });
    const copyPick = { kind: 'copy' as const, candidates: [1, 2], optional: true };
    expect(pickStatus(copyPick, new Map(), 'Test Shifter')).toBe(
      'Choose a permanent for Test Shifter to copy',
    );
    expect(pickStatus({ ...copyPick, optional: false }, new Map(), 'Test Likeness')).toBe(
      'Choose a permanent for Test Likeness',
    );
    expect(boardPickOf({ kind: 'chooseLegend', seat: 0, name: 'Hero', options: [4, 5] })).toEqual({
      kind: 'legend',
      candidates: [4, 5],
      name: 'Hero',
    });
    const attachmentPick = boardPickOf({
      kind: 'chooseAttachment',
      seat: 0,
      attachment: 9,
      options: [4, 5],
      optional: false,
    });
    expect(attachmentPick).toEqual({
      kind: 'attachment',
      candidates: [4, 5],
      optional: false,
    });
    // An Aura turned face up that may attach can also be left unattached (rule 303.4k).
    expect(
      boardPickOf({
        kind: 'chooseAttachment',
        seat: 0,
        attachment: 9,
        options: [4],
        optional: true,
      }),
    ).toEqual({ kind: 'attachment', candidates: [4], optional: true });
    if (!attachmentPick) throw new Error('no pick');
    expect(pickStatus(attachmentPick, new Map())).toBe('Choose what the Aura enchants');
    const attackPick = boardPickOf({
      kind: 'chooseAttackTarget',
      seat: 0,
      creature: 7,
      options: [
        { kind: 'player', value: 1 },
        { kind: 'planeswalker', value: 12 },
      ],
    });
    expect(attackPick).toEqual({ kind: 'attackTarget', candidates: [12], seats: [1] });
    if (!attackPick) throw new Error('no pick');
    expect(pickStatus(attackPick, new Map())).toBe(
      'Choose a player or permanent for the creature to attack',
    );
    const roomPick = boardPickOf({ kind: 'chooseRoom', seat: 0, dungeon: 3, options: [1, 2] });
    expect(roomPick).toEqual({ kind: 'room', candidates: [], dungeon: 3, rooms: [1, 2] });
    if (!roomPick) throw new Error('no pick');
    expect(pickStatus(roomPick, new Map())).toBe('Choose the next room of the dungeon');
    expect(
      boardPickOf({
        kind: 'chooseDamageSource',
        seat: 0,
        options: [3, 9],
        sourceName: '',
        text: '',
      }),
    ).toEqual({ kind: 'damageSource', candidates: [3, 9] });
    expect(boardPickOf(sacrifice)?.candidates).toEqual([1, 2]);
    expect(boardPickOf(crew)?.candidates).toEqual([1, 2]);
    expect(boardPickOf({ kind: 'chooseParty', seat: 0, options: [1, 2] })?.kind).toBe('party');
    expect(boardPickOf({ kind: 'chooseSector', seat: 0, creatures: [[1, 1]] })?.kind).toBe(
      'sector',
    );
    expect(boardPickOf({ kind: 'mulligan', seat: 0, mulliganCount: 0 })).toBeNull();
    expect(boardPickOf(null)).toBeNull();
  });
});

describe('a sacrifice cost picked on the board', () => {
  const pick = boardPickOf(sacrifice);
  if (!pick) throw new Error('no pick');

  it('is ready with exactly the count, from a pile and a single permanent', () => {
    expect(pickReady(pick, new Map([[1, '1']]))).toBe(false);
    expect(
      pickReady(
        pick,
        new Map([
          [1, '1'],
          [2, '1'],
        ]),
      ),
    ).toBe(true);
    expect(pickReady(pick, new Map([[1, '3']]))).toBe(false);
  });

  it('takes what the cost still needs from a pile, and says how many are chosen', () => {
    expect(defaultPileQty(pick, new Map(), 1)).toBe(2n);
    expect(defaultPileQty(pick, new Map([[2, '1']]), 1)).toBe(1n);
    expect(pickStatus(pick, new Map([[2, '1']]))).toBe('Sacrifice 2: creature (1/2 chosen)');
  });
});

describe('a crew cost picked on the board', () => {
  const pick = boardPickOf(crew);
  if (!pick) throw new Error('no pick');

  it('is ready with enough power, and takes enough of a pile to reach it', () => {
    expect(pickReady(pick, new Map([[1, '2']]))).toBe(false);
    expect(pickReady(pick, new Map([[1, '3']]))).toBe(true);
    expect(defaultPileQty(pick, new Map([[2, '1']]), 1)).toBe(2n);
    expect(pickStatus(pick, new Map([[1, '1']]))).toBe(
      'Crew 5: tap creatures with power 5 or more (2 chosen)',
    );
  });
});

describe('attackCostOf', () => {
  it('adds what each declared attacker pays to attack its defender', () => {
    const costs: [{ kind: 'player'; value: number }, number][] = [
      [{ kind: 'player', value: 1 }, 2],
    ];
    const attacks = new Map([
      [1, { qty: '2', defender: { kind: 'player' as const, value: 1 } }],
      [2, { qty: '1', defender: { kind: 'player' as const, value: 2 } }],
    ]);
    expect(attackCostOf(costs, attacks)).toBe(4);
    expect(attackCostOf([], attacks)).toBe(0);
  });
});
describe('the order of replacement effects', () => {
  const event = { kind: 'draw', player: 0, count: '1' } as unknown as Extract<
    DecisionRequest,
    { kind: 'chooseReplacement' }
  >['event'];
  const option = (effectId: bigint, source: number | null) => ({
    effectId,
    description: 'The damage is doubled',
    sourceName: 'Test Amplifier',
    source,
  });

  it('is picked by clicking the sources when each effect has its own permanent', () => {
    const pick = boardPickOf({
      kind: 'chooseReplacement',
      seat: 0,
      event,
      options: [option(1n, 7), option(2n, 9)],
    });
    expect(pick).toEqual({
      kind: 'replacement',
      candidates: [7, 9],
      optionOf: new Map([
        [7, 0],
        [9, 1],
      ]),
    });
    if (pick === null) throw new Error('expected a pick');
    expect(pickStatus(pick, new Map())).toContain('click the permanent');
  });

  it('is listed in a dialog when a source has no tile or has two of the effects', () => {
    const noTile = boardPickOf({
      kind: 'chooseReplacement',
      seat: 0,
      event,
      options: [option(1n, 7), option(2n, null)],
    });
    const twice = boardPickOf({
      kind: 'chooseReplacement',
      seat: 0,
      event,
      options: [option(1n, 7), option(2n, 7)],
    });
    expect(noTile).toBeNull();
    expect(twice).toBeNull();
  });
});
describe('a party picked on the board', () => {
  const battlefield = [
    makeGroupView(1, { state: makeObjectViewState({ subtypes: ['Cleric'] }) }),
    makeGroupView(2, { state: makeObjectViewState({ subtypes: ['Rogue'] }) }),
    makeGroupView(3, { state: makeObjectViewState({ subtypes: ['Rogue'] }) }),
    makeGroupView(4, { state: makeObjectViewState({ subtypes: ['Cleric', 'Rogue'] }) }),
  ];
  const pick = boardPickOf({ kind: 'chooseParty', seat: 0, options: [1, 2, 3, 4] }, battlefield);
  if (pick?.kind !== 'party') throw new Error('no party pick');

  it('allows one creature per party type and rejects a duplicate slot', () => {
    expect(pickReady(pick, new Map())).toBe(true);
    expect(canAddPartyMember(pick, new Map(), 1)).toBe(true);
    expect(canAddPartyMember(pick, new Map([[2, '1']]), 3)).toBe(false);
    // Cleric+Rogue can fill Cleric when Rogue is already taken.
    expect(canAddPartyMember(pick, new Map([[2, '1']]), 4)).toBe(true);
    expect(
      pickStatus(
        pick,
        new Map([
          [1, '1'],
          [2, '1'],
        ]),
      ),
    ).toBe('Choose your party: click creatures to keep (2/4 chosen)');
  });
});

describe('sectors picked on the board', () => {
  const pick = boardPickOf({
    kind: 'chooseSector',
    seat: 0,
    creatures: [
      [1, 1],
      [2, 2],
    ],
  });
  if (pick?.kind !== 'sector') throw new Error('no sector pick');

  it('names sectors and is ready once every creature has one', () => {
    expect(sectorName(0)).toBe('Alpha');
    expect(sectorName(1)).toBe('Beta');
    expect(sectorName(2)).toBe('Gamma');
    expect(pickReady(pick, new Map([[1, '1']]))).toBe(false);
    expect(
      pickReady(
        pick,
        new Map([
          [1, '1'],
          [2, '2'],
        ]),
      ),
    ).toBe(true);
    expect(pickStatus(pick, new Map([[1, '1']]))).toBe(
      'Choose sectors: click each creature for Alpha, Beta, or Gamma (1/2 set)',
    );
  });
});
describe('boardPickOf for a sticker', () => {
  it('asks the player to click the permanent that gets the sticker', () => {
    const request: DecisionRequest = {
      kind: 'chooseStickerTarget',
      seat: 0,
      sticker: { id: 1, kind: { name: 'Dark' }, ticketCost: 0 },
      candidates: [4, 7],
    };
    const pick = boardPickOf(request);
    expect(pick).toEqual({ kind: 'sticker', candidates: [4, 7], what: 'Name sticker: Dark' });
    if (pick === null) throw new Error('no pick');
    expect(pickStatus(pick, new Map())).toContain('Name sticker: Dark');
  });
});

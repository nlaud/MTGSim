import { describe, expect, it } from 'vitest';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { PermanentPickPurpose } from '../../generated/PermanentPickPurpose';
import {
  attackCostOf,
  boardPickOf,
  canAddPartyMember,
  defaultPileQty,
  mostOfPile,
  pickReady,
  pickStatus,
} from './boardPick';
import { sectorName } from './sectorName';
import { makeGroupView, makeObjectViewState } from './testGroups';

const sacrifice: DecisionRequest = {
  kind: 'chooseSacrifice',
  seat: 0,
  filter: { hasType: 'creature' },
  count: '2',
  upTo: false,
  materialsAtLeast: null,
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
  keyword: 'crew',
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

  it('never offers more of a pile than the cost still needs', () => {
    if (pick.kind !== 'sacrifice') throw new Error('not a sacrifice');
    expect(mostOfPile(pick, new Map(), 1)).toBe(2n);
    expect(mostOfPile(pick, new Map([[2, '1']]), 1)).toBe(1n);
    expect(mostOfPile(pick, new Map(), 2)).toBe(1n);
    expect(mostOfPile(pick, new Map([[1, '2']]), 2)).toBe(1n);
  });
});

describe('the creatures that a creature with devour takes', () => {
  const pick = boardPickOf({ ...sacrifice, upTo: true, count: '6', sourceName: 'Test Maw' });
  if (pick === null) throw new Error('the pick is on the board');

  it('is ready with any number, one of a pile at first', () => {
    expect(pick.kind).toBe('devour');
    expect(pickReady(pick, new Map())).toBe(false);
    expect(pickReady(pick, new Map([[1, '3']]))).toBe(true);
    expect(defaultPileQty(pick, new Map(), 1)).toBe(1n);
    expect(pickStatus(pick, new Map([[1, '3']]), 'Test Maw')).toBe(
      'Test Maw: click each creature to devour (3 chosen)',
    );
  });
});

describe('the materials of craft', () => {
  const pickFor = (materialsAtLeast: number) => {
    const pick = boardPickOf({
      ...sacrifice,
      materialsAtLeast,
      count: '3',
      sourceName: 'Test Kiln',
    });
    if (pick === null) throw new Error('the pick is on the board');
    return pick;
  };

  it('needs what the graveyard cannot give, and no more than the cost', () => {
    const pick = pickFor(2);
    expect(pick.kind).toBe('materials');
    expect(pickReady(pick, new Map([[1, '1']]))).toBe(false);
    expect(pickReady(pick, new Map([[1, '2']]))).toBe(true);
    expect(pickReady(pick, new Map([[1, '4']]))).toBe(false);
    expect(pickStatus(pick, new Map([[1, '2']]), 'Test Kiln')).toBe(
      'Test Kiln: click each creature to exile (2 chosen)',
    );
  });

  it('says that cards in the graveyard can pay for all of it', () => {
    const pick = pickFor(0);
    expect(pickReady(pick, new Map())).toBe(false);
    expect(pickStatus(pick, new Map(), 'Test Kiln')).toBe(
      'Test Kiln: click each creature to exile, or use cards in your graveyard (0 chosen)',
    );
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
      'Crew 5: tap creatures with total power 5 or more (2 so far)',
    );
  });

  it('names saddle', () => {
    const saddle = boardPickOf({ ...crew, keyword: 'saddle' });
    if (!saddle) throw new Error('no pick');
    expect(pickStatus(saddle, new Map())).toBe(
      'Saddle 5: tap creatures with total power 5 or more (0 so far)',
    );
  });

  it('needs a creature to station, even one with power 0', () => {
    const station = boardPickOf({
      ...crew,
      keyword: 'station',
      power: 0,
      options: [[1, '1', 0]],
    });
    if (!station) throw new Error('no pick');
    expect(pickReady(station, new Map())).toBe(false);
    expect(pickReady(station, new Map([[1, '1']]))).toBe(true);
    expect(pickStatus(station, new Map([[1, '1']]))).toContain('(0 so far)');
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
  const option = (source: number | null) => ({
    description: 'The damage is doubled',
    sourceName: 'Test Amplifier',
    source,
  });

  it('is picked by clicking the sources when each effect has its own permanent', () => {
    const pick = boardPickOf({
      kind: 'chooseReplacement',
      seat: 0,
      event,
      options: [option(7), option(9)],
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
      options: [option(7), option(null)],
    });
    const twice = boardPickOf({
      kind: 'chooseReplacement',
      seat: 0,
      event,
      options: [option(7), option(7)],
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

describe('the behold pick', () => {
  const request: DecisionRequest = {
    kind: 'chooseBehold',
    seat: 0,
    quality: 'Dragon',
    options: [4, 7],
    orPay: {
      generic: 2,
      white: 0,
      blue: 0,
      black: 0,
      red: 0,
      green: 0,
      colorless: 0,
      hybrid: [],
      phyrexian: [],
      snow: 0,
      x: 0,
    },
    cancellable: true,
    sourceName: 'Test Hatchling',
    text: '',
  };

  it('lights only the permanents of the options, and offers to pay instead', () => {
    const pick = boardPickOf(request, [makeGroupView(4), makeGroupView(5)]);
    expect(pick).toEqual({ kind: 'behold', candidates: [4], quality: 'Dragon', orPay: '{2}' });
    expect(pick && pickStatus(pick, new Map())).toBe(
      'Behold a Dragon: click a Dragon you control or a Dragon card in your hand',
    );
  });

  it('has nothing to pay instead for an optional behold', () => {
    expect(boardPickOf({ ...request, orPay: null }, [])).toEqual({
      kind: 'behold',
      candidates: [],
      quality: 'Dragon',
      orPay: null,
    });
  });
});

describe('boardPickOf for proliferate and permanent picks', () => {
  it('maps chooseProliferate to permanent and player candidates and is always ready', () => {
    const pick = boardPickOf({
      kind: 'chooseProliferate',
      seat: 0,
      permanentOptions: [
        [3, '1'],
        [7, '4'],
      ],
      playerOptions: [1],
      sourceName: 'Test Pulse',
      text: '',
    });
    expect(pick).toEqual({
      kind: 'proliferate',
      candidates: [3, 7],
      max: new Map([
        [3, '1'],
        [7, '4'],
      ]),
      players: [1],
    });
    expect(pick && defaultPileQty(pick, new Map(), 7)).toBe(4n);
    expect(pick && pickReady(pick, new Map())).toBe(true);
    expect(pick && pickStatus(pick, new Map([[3, '1']]))).toBe(
      'Proliferate: click permanents and players with counters (1 chosen)',
    );
  });

  it('says what happens to the one permanent that an effect asks for', () => {
    const statusOf = (purpose: PermanentPickPurpose) => {
      const pick = boardPickOf({
        kind: 'choosePermanent',
        seat: 0,
        cancellable: false,
        purpose,
        options: [2, 4],
        sourceName: 'Test Grove',
        text: '',
      });
      return pick && pickStatus(pick, new Map(), 'Test Grove');
    };
    expect(statusOf({ kind: 'putCounters' })).toBe(
      'Test Grove: click the permanent to put the counters on',
    );
    expect(statusOf({ kind: 'exile' })).toBe('Test Grove: click the permanent to exile');
    expect(statusOf({ kind: 'affect' })).toBe('Test Grove: click the permanent it affects');
    expect(statusOf({ kind: 'returnToHand', count: 1 })).toBe(
      "Test Grove: click a permanent to return to its owner's hand",
    );
  });

  it('maps choosePermanent for populate, bolster, and amass', () => {
    const populate = boardPickOf({
      kind: 'choosePermanent',
      seat: 0,
      cancellable: false,
      purpose: { kind: 'populate' },
      options: [2, 4],
      sourceName: 'Test Song',
      text: '',
    });
    expect(populate && pickStatus(populate, new Map())).toBe(
      'Populate: click a creature token you control to copy',
    );
    const exploit = boardPickOf({
      kind: 'choosePermanent',
      seat: 0,
      cancellable: true,
      purpose: { kind: 'exploit' },
      options: [2, 4],
      sourceName: 'Test Ghoul',
      text: '',
    });
    expect(exploit && pickStatus(exploit, new Map())).toBe(
      'Exploit: click a creature you control to sacrifice, or decline',
    );
    const harmonize = (mayDecline: boolean) => {
      const pick = boardPickOf({
        kind: 'choosePermanent',
        seat: 0,
        cancellable: true,
        purpose: { kind: 'harmonize', mayDecline },
        options: [2, 4],
        sourceName: 'Test Song',
        text: '',
      });
      return pick && pickStatus(pick, new Map());
    };
    expect(harmonize(true)).toBe(
      'Harmonize: click an untapped creature you control to tap. Its power lowers the cost of the spell, or decline',
    );
    expect(harmonize(false)).toBe(
      'Harmonize: click an untapped creature you control to tap. Its power lowers the cost of the spell',
    );
    const bolster = boardPickOf({
      kind: 'choosePermanent',
      seat: 0,
      cancellable: false,
      purpose: { kind: 'bolster', count: 2 },
      options: [2, 4],
      sourceName: 'Test Call',
      text: '',
    });
    expect(bolster && pickStatus(bolster, new Map())).toBe(
      'Bolster 2: click a creature with the least toughness',
    );
    const amass = boardPickOf({
      kind: 'choosePermanent',
      seat: 0,
      cancellable: false,
      purpose: { kind: 'amass', subtype: 'Orc', count: 3 },
      options: [2, 4],
      sourceName: 'Test Horde',
      text: '',
    });
    expect(amass && pickStatus(amass, new Map())).toBe(
      'Amass Orcs 3: click an Army creature you control',
    );
  });
});

describe('exert, player and explore picks', () => {
  const pile = makeGroupView(4, { qty: '3' });

  it('exerts whole piles by default and needs one attacker for the confirm button', () => {
    const pick = boardPickOf({ kind: 'chooseExert', seat: 0, options: [4] }, [pile]);
    if (pick?.kind !== 'exert') throw new Error('no exert pick');
    expect(pick.candidates).toEqual([4]);
    expect(pickReady(pick, new Map())).toBe(false);
    expect(defaultPileQty(pick, new Map(), 4)).toBe(3n);
    expect(pickReady(pick, new Map([[4, '2']]))).toBe(true);
    expect(pickStatus(pick, new Map([[4, '2']]))).toContain('(2 chosen)');
  });

  it('offers the seats of a player choice and no permanents', () => {
    const pick = boardPickOf({
      kind: 'choosePlayer',
      seat: 0,
      options: [1, 2],
      assists: false,
      gift: null,
      cancellable: false,
      sourceName: 'Test Duel',
      text: 'Choose an opponent to clash with.',
    });
    expect(pick).toMatchObject({ kind: 'player', candidates: [], seats: [1, 2] });
    expect(pick && pickStatus(pick, new Map(), 'Test Duel')).toBe(
      'Choose a player for Test Duel: click a seat',
    );
  });

  it('names the gift that the chosen opponent gets', () => {
    const pick = boardPickOf({
      kind: 'choosePlayer',
      seat: 0,
      options: [1, 2],
      assists: false,
      gift: 'tappedFish',
      cancellable: true,
      sourceName: 'Test Pond',
      text: '',
    });
    expect(pick && pickStatus(pick, new Map(), 'Test Pond')).toBe(
      'Gift for Test Pond: click the opponent who gets a tapped Fish',
    );
  });

  it('offers the helpers of a spell with assist, and the caster only as a button', () => {
    const pick = boardPickOf({
      kind: 'choosePlayer',
      seat: 0,
      options: [0, 2],
      assists: true,
      gift: null,
      cancellable: true,
      sourceName: 'Test Bridge',
      text: '',
    });
    expect(pick).toMatchObject({ kind: 'player', seats: [2], alone: 0 });
    expect(pick && pickStatus(pick, new Map(), 'Test Bridge')).toBe(
      'Assist: click a player who may pay for Test Bridge',
    );
  });

  it('asks which creature explores first', () => {
    const pick = boardPickOf({
      kind: 'choosePermanent',
      seat: 0,
      cancellable: false,
      options: [4, 5],
      purpose: { kind: 'explore' },
      sourceName: '',
      text: '',
    });
    expect(pick && pickStatus(pick, new Map())).toContain('explores first');
  });

  it('counts players and permanents together when proliferating', () => {
    const pick = boardPickOf({
      kind: 'chooseProliferate',
      seat: 0,
      permanentOptions: [[4, '1']],
      playerOptions: [1],
      sourceName: '',
      text: '',
    });
    expect(pick && pickStatus(pick, new Map([[4, '1']]), '', 1)).toContain('(2 chosen)');
  });
});

import { describe, expect, it } from 'vitest';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { ManaCost } from '../../generated/ManaCost';
import type { ManaPool } from '../../generated/ManaPool';
import { canCancel, declineLabel } from './cancellable';

const noCost: ManaCost = {
  white: 0,
  blue: 0,
  black: 0,
  red: 0,
  green: 0,
  colorless: 0,
  generic: 0,
  x: 0,
  hybrid: [],
  phyrexian: [],
  snow: 0,
};
const noPool: ManaPool = {
  white: '0',
  blue: '0',
  black: '0',
  red: '0',
  green: '0',
  colorless: '0',
  snow: '0',
  restricted: [],
};

const PILE_CARD = { name: 'A', cardId: null };
const NO_TEXT = { sourceName: '', text: '', askedFor: null };

const requests: [string, DecisionRequest, boolean][] = [
  [
    'targets for a spell being cast',
    {
      kind: 'chooseTargets',
      seat: 0,
      spellGroupId: 1,
      targets: [],
      legalChoices: [],
      current: [],
      cancellable: true,
      ...NO_TEXT,
    },
    true,
  ],
  [
    'targets for a triggered ability that must target',
    {
      kind: 'chooseTargets',
      seat: 0,
      spellGroupId: 1,
      targets: [],
      legalChoices: [],
      current: [],
      cancellable: false,
      ...NO_TEXT,
    },
    false,
  ],
  [
    'new targets for a copy',
    {
      kind: 'chooseTargets',
      seat: 0,
      spellGroupId: 1,
      targets: [],
      legalChoices: [],
      current: [{ kind: 'player', value: 1 }],
      cancellable: false,
      ...NO_TEXT,
    },
    false,
  ],
  [
    'payment of a spell being cast',
    {
      kind: 'payMana',
      seat: 0,
      cost: noCost,
      manaPool: noPool,
      remaining: noCost,
      canAutoPay: true,
      manaAbilities: [],
      convoke: [],
      payableWithLife: [],
      cancellable: true,
    },
    true,
  ],
  [
    'modes of a spell being cast',
    {
      kind: 'chooseModes',
      seat: 0,
      spellGroupId: 1,
      minModes: 1,
      maxModes: 1,
      modes: [],
      legalModes: [],
      cancellable: true,
      allowRepeat: false,
      pawprintBudget: null,
      modePawprints: [],
      modeCosts: [],
      escalate: [],
    },
    true,
  ],
  [
    'modes of a triggered or copied ability',
    {
      kind: 'chooseModes',
      seat: 0,
      spellGroupId: 1,
      minModes: 1,
      maxModes: 1,
      modes: [],
      legalModes: [],
      cancellable: false,
      allowRepeat: false,
      pawprintBudget: null,
      modePawprints: [],
      modeCosts: [],
      escalate: [],
    },
    false,
  ],
  [
    'X of a spell being cast',
    {
      kind: 'chooseX',
      seat: 0,
      spellGroupId: 1,
      min: '0',
      max: null,
      cancellable: true,
      paysLife: false,
      assists: null,
      ...NO_TEXT,
    },
    true,
  ],
  [
    'sacrifice for a cost',
    {
      kind: 'chooseSacrifice',
      seat: 0,
      filter: 'selfRef',
      count: '1',
      upTo: false,
      materialsAtLeast: null,
      options: [],
      cancellable: true,
      ...NO_TEXT,
    },
    true,
  ],
  [
    'crew',
    {
      kind: 'chooseCrew',
      seat: 0,
      vehicle: 1,
      keyword: 'crew',
      power: 1,
      options: [],
      cancellable: true,
    },
    true,
  ],
  [
    'face of a card being cast',
    { kind: 'chooseFace', seat: 0, spellGroupId: 1, options: [], cancellable: true },
    true,
  ],
  ['mulligan', { kind: 'mulligan', seat: 0, mulliganCount: 0 }, false],
  [
    'bottoming after a mulligan',
    { kind: 'londonMulliganBottom', seat: 0, count: 1, cards: [] },
    false,
  ],
  ['priority', { kind: 'priority', seat: 0, actions: [], blocked: [] }, false],
  ['discard to hand size', { kind: 'discardToHandSize', seat: 0, count: 1, cards: [] }, false],
  [
    'colors of mana',
    { kind: 'chooseColorChoice', seat: 0, options: [], amount: '1', mode: 'same' },
    false,
  ],
  [
    'attackers',
    {
      kind: 'declareAttackers',
      seat: 0,
      legalAttackers: [],
      defenders: [],
      attackCosts: [],
      bandRules: [],
    },
    false,
  ],
  [
    'blockers',
    { kind: 'declareBlockers', seat: 0, legalBlockers: [], attackers: [], blockCost: 0 },
    false,
  ],
  [
    'combat damage assignment',
    { kind: 'assignCombatDamage', seat: 0, firstStrike: false, choices: [] },
    false,
  ],
  ['trigger order', { kind: 'orderTriggers', seat: 0, groups: [] }, false],
  [
    'replacement choice',
    {
      kind: 'chooseReplacement',
      seat: 0,
      event: { kind: { kind: 'lifeChange', player: 0, delta: 1n }, qty: '1' },
      options: [],
    },
    false,
  ],
  [
    'a "you may" ability',
    { kind: 'chooseOptional', skipsStep: false, seat: 0, ability: 1, ...NO_TEXT },
    false,
  ],
  [
    'ward payment',
    { kind: 'payWard', seat: 0, spell: 1, wardSource: 2, cost: [], ...NO_TEXT },
    false,
  ],
  [
    'an "unless you pay" effect',
    {
      kind: 'payUnless',
      seat: 0,
      source: 1,
      cost: [],
      ifPaid: false,
      orSacrificeSource: false,
      ...NO_TEXT,
    },
    false,
  ],
  [
    'the Aura attachment',
    { kind: 'chooseAttachment', seat: 0, attachment: 1, options: [2, 3], optional: false },
    false,
  ],
  ['the dungeon room', { kind: 'chooseRoom', seat: 0, dungeon: 1, options: [2, 3] }, false],
  ['the dungeon card', { kind: 'chooseDungeon', seat: 0, options: ['a', 'b'] }, false],
  ['the legend rule', { kind: 'chooseLegend', seat: 0, name: 'X', options: [1, 2] }, false],
  ['separating piles', { kind: 'separatePiles', seat: 0, cards: [PILE_CARD] }, false],
  [
    'choosing a pile',
    { kind: 'choosePile', seat: 0, piles: [[PILE_CARD], []], purpose: 'hand' },
    false,
  ],
  ['choosing a party', { kind: 'chooseParty', seat: 0, options: [1, 2] }, false],
  ['choosing sectors', { kind: 'chooseSector', seat: 0, creatures: [[1, 1]] }, false],
  [
    'what to copy',
    { kind: 'chooseCopy', seat: 0, object: 1, candidates: [], optional: true, ...NO_TEXT },
    false,
  ],
  ['game over', { kind: 'gameOver', winner: null, reason: 'done' }, false],
];

describe('canCancel', () => {
  it.each(requests)('for %s', (_name, request, expected) => {
    expect(canCancel(request)).toBe(expected);
  });

  it('is false when there is no request', () => {
    expect(canCancel(null)).toBe(false);
    expect(canCancel(undefined)).toBe(false);
  });
});

describe('declineLabel', () => {
  it.each([
    ['exploit', "Don't exploit"],
    ['encode', "Don't encode"],
    ['populate', null],
  ] as const)('for %s', (kind, label) => {
    const request: DecisionRequest = {
      kind: 'choosePermanent',
      seat: 0,
      purpose: { kind },
      options: [1],
      cancellable: true,
      ...NO_TEXT,
    };
    expect(declineLabel(request)).toBe(label);
    expect(canCancel(request)).toBe(label === null);
  });

  it.each([
    [true, "Don't tap a creature"],
    [false, null],
  ])('for harmonize when declining is %s', (mayDecline, label) => {
    const request: DecisionRequest = {
      kind: 'choosePermanent',
      seat: 0,
      purpose: { kind: 'harmonize', mayDecline },
      options: [1],
      cancellable: true,
      ...NO_TEXT,
    };
    expect(declineLabel(request)).toBe(label);
    expect(canCancel(request)).toBe(!mayDecline);
  });
});

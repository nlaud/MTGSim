import type { CardDetail } from '../../generated/CardDetail';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import type { ObjectState } from '../../generated/ObjectState';
import type { ObjectViewState } from '../../generated/ObjectViewState';

export function makeObjectState(overrides: Partial<ObjectState> = {}): ObjectState {
  return {
    kind: { kind: 'card', value: 'default-card-id' },
    isCopy: false,
    unlocked: 0,
    classLevel: 0,
    solved: false,
    prepared: false,
    prepareCopy: false,
    owner: 0,
    controller: 0,
    tapped: false,
    faceDown: false,
    summoningSick: false,
    counters: {},
    stickers: [],
    markedDamage: 0,
    deathtouchDamage: false,
    regenerationShields: 0,
    appliedEffects: [],
    targets: [],
    attacking: null,
    band: null,
    blocking: null,
    attachedTo: null,
    attachedToPlayer: null,
    protector: null,
    sector: null,
    storedDieRolls: [],
    defeated: false,
    activationsThisTurn: {},
    loyaltyActivatedThisTurn: false,
    triggersThisTurn: {},
    chosenModes: [],
    xValue: null,
    division: [],
    castFor: null,
    optionalCostsPaid: [],
    spliced: [],
    additionalCostPaid: null,
    monstrous: false,
    exertedBy: [],
    ringBearerFor: null,
    suspected: false,
    unearthed: false,
    paired: null,
    castFromHand: false,
    harnessed: false,
    hauntedBy: [],
    commander: null,
    ventureRoom: null,
    ...overrides,
  };
}

export function makeObjectViewState(overrides: Partial<ObjectViewState> = {}): ObjectViewState {
  return {
    kind: { kind: 'card', value: 'default-card-id' },
    owner: 0,
    controller: 0,
    tapped: false,
    unlocked: 0,
    classLevel: 0,
    solved: false,
    prepared: false,
    faceDownWard: false,
    doors: [],
    turnUpCosts: [],
    flipped: false,
    merged: [],
    chosenColors: [],
    faceDown: false,
    summoningSick: false,
    counters: {},
    stickers: [],
    currentName: null,
    markedDamage: 0,
    effectivePower: null,
    effectiveToughness: null,
    effectiveKeywords: [],
    appliedEffects: [],
    targets: [],
    attacking: null,
    band: null,
    blocking: null,
    attachedTo: null,
    attachedToPlayer: null,
    protector: null,
    sector: null,
    storedDieRolls: [],
    trace: [],
    abilities: [],
    cardTypes: [],
    typesInPlay: false,
    supertypes: [],
    subtypes: [],
    colors: [],
    xValue: null,
    currentFace: 0,
    chosenModes: [],
    optionalCostsPaid: [],
    isCopy: false,
    spliced: [],
    castFor: null,
    commander: null,
    goadedBy: [],
    detained: false,
    monstrous: false,
    exertedBy: [],
    ringBearer: false,
    suspected: false,
    unearthed: false,
    paired: null,
    harnessed: false,
    hauntedBy: [],
    regenerationShields: 0,
    ...overrides,
  };
}

export function makeCardDetail(name: string, overrides: Partial<CardDetail> = {}): CardDetail {
  return {
    oracleId: `${name.toLowerCase().replace(/[^a-z0-9]+/g, '-')}-oracle-id`,
    name,
    layout: 'normal',
    manaCost: '',
    cmc: 0,
    typeLine: 'Creature',
    oracleText: '',
    colors: [],
    colorIdentity: [],
    keywords: [],
    legalities: {},
    power: null,
    toughness: null,
    loyalty: null,
    defense: null,
    defaultPrintingId: `${name.toLowerCase().replace(/[^a-z0-9]+/g, '-')}-printing-id`,
    faces: [],
    rulings: [],
    ...overrides,
  };
}

export function permanent(
  id: number,
  cardId: string,
  state: Partial<ObjectState> = {},
  qty = '1',
): Group {
  return {
    id,
    qty,
    pinned: false,
    state: makeObjectState({
      kind: { kind: 'card', value: cardId },
      ...state,
    }),
  };
}

export function makeGroupView(id: number, overrides: Partial<GroupView> = {}): GroupView {
  return {
    id,
    qty: '1',
    pinned: false,
    state: makeObjectViewState(),
    ...overrides,
  };
}

export function tokenGroup(overrides: Partial<ObjectViewState> = {}, qty = '1'): GroupView {
  return {
    id: 1,
    qty,
    pinned: false,
    state: makeObjectViewState({
      kind: {
        kind: 'token',
        value: {
          name: 'Elephant token',
          cardTypes: ['creature'],
          supertypes: [],
          subtypes: ['Elephant'],
          colors: ['green'],
          power: 3,
          toughness: 3,
          keywords: [],
          abilities: [],
          manaCost: null,
          source: 'maker-oracle-id',
        },
      },
      ...overrides,
    }),
  };
}

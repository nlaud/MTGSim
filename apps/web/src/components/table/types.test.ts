import { describe, expect, it } from 'vitest';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import type { ObjectViewState } from '../../generated/ObjectViewState';
import { getGroupCardInfo, tokenArtKey, turnOrderLabel } from './types';

function tokenGroup(overrides: Partial<ObjectViewState>): GroupView {
  return {
    id: 1,
    qty: '1',
    pinned: false,
    state: {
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
      owner: 0,
      controller: 0,
      tapped: false,
      faceDown: false,
      summoningSick: false,
      counters: {},
      markedDamage: 0,
      effectivePower: null,
      effectiveToughness: null,
      effectiveKeywords: [],
      appliedEffects: [],
      targets: [],
      attacking: null,
      blocking: null,
      attachedTo: null,
      protector: null,
      trace: [],
      abilities: [],
      cardTypes: ['creature'],
      supertypes: [],
      subtypes: ['Elephant'],
      colors: ['green'],
      xValue: null,
      chosenModes: [],
      kickerPaid: false,
      castWithFlashback: false,
      ...overrides,
    },
  };
}

describe('getGroupCardInfo power and toughness', () => {
  it('shows the printed numbers when nothing changed them', () => {
    expect(getGroupCardInfo(tokenGroup({}), {}).powerToughness).toBe('3/3');
  });

  it('adds until end of turn changes and counters', () => {
    const group = tokenGroup({ effectivePower: 8, effectiveToughness: 8, counters: { p1P1: '2' } });
    expect(getGroupCardInfo(group, {}).powerToughness).toBe('8/8');
  });
});

describe('getGroupCardInfo token art', () => {
  it('uses the printing found for the token definition', () => {
    const group = tokenGroup({});
    const kind = group.state.kind;
    if (kind?.kind !== 'token') throw new Error('expected a token');
    const art = { [tokenArtKey(kind.value)]: 'elephant-printing' };
    expect(getGroupCardInfo(group, {}, art).printingId).toBe('elephant-printing');
  });

  it('has no printing before the art is found, or when none fits', () => {
    expect(getGroupCardInfo(tokenGroup({}), {}).printingId).toBeNull();
  });
});

describe('getGroupCardInfo damage', () => {
  it('reports the damage marked this turn', () => {
    expect(getGroupCardInfo(tokenGroup({ markedDamage: 2 }), {}).damage).toBe(2);
  });
});

describe('getGroupCardInfo faces', () => {
  const face = (faceIndex: number, name: string, typeLine: string, power: string | null) => ({
    faceIndex,
    name,
    manaCost: '',
    typeLine,
    oracleText: '',
    power,
    toughness: power,
  });
  const detail = {
    oracleId: 'two-faced',
    name: 'Test Day // Test Night',
    typeLine: 'Creature - Human // Creature - Werewolf',
    keywords: [],
    defaultPrintingId: 'printing',
    power: '2',
    toughness: '2',
    faces: [
      face(0, 'Test Day', 'Creature - Human', '2'),
      face(1, 'Test Night', 'Creature - Werewolf', '4'),
    ],
  } as unknown as CardDetail;
  const cardGroup = (currentFace: number): GroupView => {
    const group = tokenGroup({ currentFace });
    group.state.kind = { kind: 'card', value: 'two-faced' };
    return group;
  };

  it('shows the face that is up', () => {
    const front = getGroupCardInfo(cardGroup(0), { 'two-faced': detail });
    expect(front).toMatchObject({ name: 'Test Day', faceIndex: 0, powerToughness: '2/2' });
    const back = getGroupCardInfo(cardGroup(1), { 'two-faced': detail });
    expect(back).toMatchObject({ name: 'Test Night', faceIndex: 1, powerToughness: '4/4' });
  });
});

describe('turnOrderLabel', () => {
  it('says who is on the play and on the draw in a two-player game', () => {
    expect(turnOrderLabel(1, 1, 2)).toBe('1st, on the play');
    expect(turnOrderLabel(0, 1, 2)).toBe('2nd, on the draw');
  });

  it('counts places from the first seat in a bigger game', () => {
    expect(turnOrderLabel(2, 2, 4)).toBe('1st');
    expect(turnOrderLabel(0, 2, 4)).toBe('3rd');
    expect(turnOrderLabel(1, 2, 4)).toBe('4th');
  });
});

import { describe, expect, it } from 'vitest';
import type { Group } from '../../generated/Group';
import { getGroupCardInfo, tokenArtKey } from './types';

function tokenGroup(overrides: Partial<Group['state']>): Group {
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
      powerModifier: 0,
      toughnessModifier: 0,
      grantedKeywords: [],
      targets: [],
      attacking: null,
      blocking: null,
      ...overrides,
    },
  } as unknown as Group;
}

describe('getGroupCardInfo power and toughness', () => {
  it('shows the printed numbers when nothing changed them', () => {
    expect(getGroupCardInfo(tokenGroup({}), {}).powerToughness).toBe('3/3');
  });

  it('adds until end of turn changes and counters', () => {
    const group = tokenGroup({ powerModifier: 3, toughnessModifier: 3, counters: { p1P1: '2' } });
    expect(getGroupCardInfo(group, {}).powerToughness).toBe('8/8');
  });
});

describe('getGroupCardInfo token art', () => {
  it('uses the printing found for the token definition', () => {
    const group = tokenGroup({});
    const kind = group.state.kind;
    if (kind.kind !== 'token') throw new Error('expected a token');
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

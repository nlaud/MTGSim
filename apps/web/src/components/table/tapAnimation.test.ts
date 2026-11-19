import { describe, expect, it } from 'vitest';
import type { FullView } from '../../generated/FullView';
import type { Group } from '../../generated/Group';
import { findTapChanges } from './tapAnimation';

function land(id: number, qty: string, tapped: boolean, card = 'forest'): Group {
  return {
    id,
    qty,
    pinned: false,
    state: {
      kind: { kind: 'card', value: card },
      owner: 0,
      controller: 0,
      tapped,
      faceDown: false,
      summoningSick: false,
      counters: {},
      markedDamage: 0,
      deathtouchDamage: false,
      powerModifier: 0,
      toughnessModifier: 0,
      grantedKeywords: [],
      targets: [],
      attacking: null,
      blocking: null,
    },
  };
}

const view = (battlefield: Group[]) => ({ battlefield }) as unknown as FullView;

describe('findTapChanges', () => {
  it('turns the new group when one land of a pile taps', () => {
    const before = view([land(1, '3', false)]);
    const after = view([land(1, '2', false), land(7, '1', true)]);
    expect(findTapChanges(before, after)).toEqual([{ groupId: 7, toTapped: true }]);
  });

  it('turns the merged pile back when lands untap', () => {
    const before = view([land(1, '2', false), land(7, '1', true)]);
    const after = view([land(9, '3', false)]);
    expect(findTapChanges(before, after)).toEqual([{ groupId: 9, toTapped: false }]);
  });

  it('does not turn a land that just entered the battlefield', () => {
    const before = view([land(1, '1', false)]);
    const after = view([land(1, '1', false), land(4, '1', true, 'swamp')]);
    expect(findTapChanges(before, after)).toEqual([]);
  });

  it('flies a land that taps onto the tapped pile it joins', () => {
    const before = view([land(1, '1', false), land(2, '2', true)]);
    const after = view([land(2, '3', true)]);
    expect(findTapChanges(before, after)).toEqual([{ groupId: 2, toTapped: true, from: 1 }]);
  });

  it('shows nothing when a pile only shrinks', () => {
    const before = view([land(1, '3', true)]);
    const after = view([land(1, '2', true)]);
    expect(findTapChanges(before, after)).toEqual([]);
  });
});

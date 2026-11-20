import { describe, expect, it } from 'vitest';
import type { FullView } from '../../generated/FullView';
import type { Group } from '../../generated/Group';
import { findRegroups } from './regroupAnimation';

function ogre(id: number, qty: string, tapped = false, controller = 0): Group {
  return {
    id,
    qty,
    pinned: false,
    state: { kind: { kind: 'card', value: 'ogre' }, controller, tapped },
  } as unknown as Group;
}

const view = (battlefield: Group[]) => ({ battlefield }) as unknown as FullView;

describe('findRegroups', () => {
  it('splits a hurt creature off its pile, and merges it back when the damage wears off', () => {
    const pile = view([ogre(1, '3')]);
    const hurt = view([ogre(1, '2'), ogre(9, '1')]);
    expect(findRegroups(pile, hurt)).toEqual([{ kind: 'split', group: 9, from: 1 }]);
    expect(findRegroups(hurt, view([ogre(1, '3')]))).toEqual([
      { kind: 'merge', group: 9, into: 1 },
    ]);
  });

  it('leaves merges that tap or untap to the tap animation', () => {
    const before = view([ogre(1, '2'), ogre(9, '1', true)]);
    const after = view([ogre(1, '3')]);
    expect(findRegroups(before, after)).toEqual([]);
  });

  it('shows nothing for creatures that arrive from another zone or another controller', () => {
    expect(findRegroups(view([]), view([ogre(4, '1')]))).toEqual([]);
    expect(
      findRegroups(view([ogre(1, '2')]), view([ogre(1, '2'), ogre(5, '1', false, 1)])),
    ).toEqual([]);
  });
});

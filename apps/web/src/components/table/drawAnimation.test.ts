import { describe, expect, it } from 'vitest';
import type { FullView } from '../../generated/FullView';
import type { Group } from '../../generated/Group';
import { findDraws } from './drawAnimation';

function pile(qty: string): Group[] {
  return [
    {
      id: 1,
      qty,
      pinned: false,
      state: {
        kind: { kind: 'card', value: 'test-card' },
        owner: 0,
        controller: 0,
        tapped: false,
        faceDown: false,
        summoningSick: false,
        counters: {},
        markedDamage: 0,
        deathtouchDamage: false,
        appliedEffects: [],
        timestamp: 0n,
        targets: [],
        attacking: null,
        blocking: null,
        attachedTo: null,
        protector: null,
        isCopy: false,
        activationsThisTurn: {},
        loyaltyActivatedThisTurn: false,
        triggersThisTurn: {},
        chosenModes: [],
        xValue: null,
        castWithFlashback: false,
        kickerPaid: false,
      },
    },
  ];
}

function view(players: { library: string; hand: string }[]): FullView {
  return {
    players: players.map((p, seat) => ({
      seat,
      life: '20',
      library: pile(p.library),
      hand: pile(p.hand),
      graveyard: [],
    })),
  } as unknown as FullView;
}

describe('findDraws', () => {
  it('finds the seat that drew and how many cards', () => {
    const before = view([
      { library: '40', hand: '7' },
      { library: '40', hand: '7' },
    ]);
    const after = view([
      { library: '40', hand: '7' },
      { library: '38', hand: '9' },
    ]);
    expect(findDraws(before, after)).toEqual([{ seat: 1, count: 2 }]);
  });

  it('sees no draw in a mulligan, which shuffles the hand back first', () => {
    const before = view([{ library: '33', hand: '7' }]);
    const after = view([{ library: '33', hand: '7' }]);
    expect(findDraws(before, after)).toEqual([]);
  });

  it('flies at most five cards for a huge draw', () => {
    const before = view([{ library: '1000000000000', hand: '0' }]);
    const after = view([{ library: '0', hand: '1000000000000' }]);
    expect(findDraws(before, after)).toEqual([{ seat: 0, count: 5 }]);
  });

  it('ignores a library that shrank without the hand growing, such as a mill', () => {
    const before = view([{ library: '40', hand: '7' }]);
    const after = view([{ library: '37', hand: '7' }]);
    expect(findDraws(before, after)).toEqual([]);
  });
});

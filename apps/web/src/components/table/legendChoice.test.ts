import { describe, expect, it } from 'vitest';
import { legendPileDetail } from './legendChoice';
import { makeGroupView, makeObjectViewState } from './testGroups';

describe('legendPileDetail', () => {
  it('tells piles apart by size, tapped, counters, damage and pile size', () => {
    const pile = makeGroupView(1, {
      qty: '2',
      state: makeObjectViewState({
        effectivePower: 3,
        effectiveToughness: 4,
        tapped: true,
        counters: { p1P1: '1' },
        markedDamage: 2,
      }),
    });
    expect(legendPileDetail(pile)).toBe('3/4, tapped, 1 +1/+1, 2 damage, pile of 2, one stays');
  });

  it('says nothing for a plain untapped noncreature', () => {
    const plain = makeGroupView(2, {
      state: makeObjectViewState({ effectivePower: null, effectiveToughness: null }),
    });
    expect(legendPileDetail(plain)).toBe('');
  });
});

import { describe, expect, it } from 'vitest';
import {
  HAND_CARD_LIMIT,
  canShowEachCard,
  groupIdOfKey,
  groupPickKey,
  handCardKey,
  isHandCardKey,
  moveKey,
  orderMatchesHand,
  reconcileHandOrder,
} from './handOrder';

function serials(start = 100) {
  let n = start;
  return () => n++;
}

describe('reconcileHandOrder', () => {
  it('gives every card its own key, in group order, for a new hand', () => {
    const order = reconcileHandOrder(
      [],
      [
        { id: 4, qty: '2' },
        { id: 9, qty: '1' },
      ],
      new Set(),
      serials(),
    );
    expect(order).toEqual(['4:100', '4:101', '9:102']);
  });

  it('keeps the arranged order and adds new cards at the right end', () => {
    const order = reconcileHandOrder(
      ['9:2', '4:0', '4:1'],
      [
        { id: 4, qty: '3' },
        { id: 9, qty: '1' },
      ],
      new Set(),
      serials(),
    );
    expect(order).toEqual(['9:2', '4:0', '4:1', '4:100']);
  });

  it('removes the card the player picked, not just any copy', () => {
    const order = reconcileHandOrder(
      ['4:0', '9:2', '4:1'],
      [
        { id: 4, qty: '1' },
        { id: 9, qty: '1' },
      ],
      new Set(['4:0']),
      serials(),
    );
    expect(order).toEqual(['9:2', '4:1']);
  });

  it('removes from the end when nothing is picked, and drops groups that left', () => {
    const order = reconcileHandOrder(
      ['4:0', '7:5', '4:1'],
      [{ id: 4, qty: '1' }],
      new Set(),
      serials(),
    );
    expect(order).toEqual(['4:0']);
  });

  it('gives up on a hand too big to show card by card', () => {
    const huge = [{ id: 1, qty: '1000000000000' }];
    expect(canShowEachCard(huge)).toBe(false);
    expect(reconcileHandOrder([], huge, new Set(), serials())).toBeNull();
    expect(canShowEachCard([{ id: 1, qty: String(HAND_CARD_LIMIT) }])).toBe(true);
  });
});

describe('orderMatchesHand', () => {
  it('checks that the order holds exactly the cards of the hand', () => {
    const hand = [
      { id: 4, qty: '2' },
      { id: 9, qty: '1' },
    ];
    expect(orderMatchesHand(['4:0', '9:1', '4:2'], hand)).toBe(true);
    expect(orderMatchesHand(['4:0', '9:1'], hand)).toBe(false);
    expect(orderMatchesHand(['4:0', '9:1', '4:2', '5:3'], hand)).toBe(false);
  });
});

describe('moveKey and groupIdOfKey', () => {
  it('moves a card to a new index', () => {
    expect(moveKey(['a', 'b', 'c', 'd'], 0, 2)).toEqual(['b', 'c', 'a', 'd']);
    expect(moveKey(['a', 'b', 'c', 'd'], 3, 0)).toEqual(['d', 'a', 'b', 'c']);
    expect(moveKey(['a', 'b'], 0, 9)).toEqual(['b', 'a']);
  });

  it('reads the group id from a hand card key and a group pick key', () => {
    expect(handCardKey(42, 7)).toBe('42:7');
    expect(groupIdOfKey(handCardKey(42, 7))).toBe(42);
    expect(groupIdOfKey(groupPickKey(42, 0))).toBe(42);
    expect(isHandCardKey(handCardKey(42, 7))).toBe(true);
    expect(isHandCardKey(groupPickKey(42, 0))).toBe(false);
  });
});

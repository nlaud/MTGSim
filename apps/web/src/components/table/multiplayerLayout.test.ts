import { describe, expect, it } from 'vitest';
import { isMultiplayer, opponentColumnCount, opponentSeatsInTurnOrder } from './multiplayerLayout';

describe('multiplayerLayout', () => {
  describe('opponentSeatsInTurnOrder', () => {
    it('returns empty for 0 or 1 seat', () => {
      expect(opponentSeatsInTurnOrder(0, 0)).toEqual([]);
      expect(opponentSeatsInTurnOrder(0, 1)).toEqual([]);
    });

    it('returns the other seat for 2-seat games', () => {
      expect(opponentSeatsInTurnOrder(0, 2)).toEqual([1]);
      expect(opponentSeatsInTurnOrder(1, 2)).toEqual([0]);
    });

    it('returns seats in clockwise turn order for 3-seat games', () => {
      expect(opponentSeatsInTurnOrder(0, 3)).toEqual([1, 2]);
      expect(opponentSeatsInTurnOrder(1, 3)).toEqual([2, 0]);
      expect(opponentSeatsInTurnOrder(2, 3)).toEqual([0, 1]);
    });

    it('returns seats in clockwise turn order for 4-seat games', () => {
      expect(opponentSeatsInTurnOrder(0, 4)).toEqual([1, 2, 3]);
      expect(opponentSeatsInTurnOrder(1, 4)).toEqual([2, 3, 0]);
      expect(opponentSeatsInTurnOrder(2, 4)).toEqual([3, 0, 1]);
      expect(opponentSeatsInTurnOrder(3, 4)).toEqual([0, 1, 2]);
    });
  });

  describe('isMultiplayer', () => {
    it('returns false for 1 or 2 seats', () => {
      expect(isMultiplayer(1)).toBe(false);
      expect(isMultiplayer(2)).toBe(false);
    });

    it('returns true for 3 or 4 seats', () => {
      expect(isMultiplayer(3)).toBe(true);
      expect(isMultiplayer(4)).toBe(true);
    });
  });

  describe('opponentColumnCount', () => {
    it('returns 0 for 0 or 1 seat', () => {
      expect(opponentColumnCount(0)).toBe(0);
      expect(opponentColumnCount(1)).toBe(0);
    });

    it('returns 1 for 2 seats', () => {
      expect(opponentColumnCount(2)).toBe(1);
    });

    it('returns playerCount - 1 for 3 and 4 seats', () => {
      expect(opponentColumnCount(3)).toBe(2);
      expect(opponentColumnCount(4)).toBe(3);
    });
  });
});

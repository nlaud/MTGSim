import { describe, expect, it } from 'vitest';
import { pawprintsLeft, pawprintsUsed } from './modeChoice';

describe('pawprints', () => {
  it('adds up the pawprints of the chosen modes, repeats included', () => {
    expect(pawprintsUsed([1, 2, 3], [0, 1])).toBe(3);
    expect(pawprintsUsed([1, 2, 3], [0, 0, 0])).toBe(3);
    expect(pawprintsUsed([], [0, 1])).toBe(0);
  });

  it('says how many are left, or none when there is no budget', () => {
    expect(pawprintsLeft(3, [1, 2, 3], [0])).toBe(2);
    expect(pawprintsLeft(null, [1, 2, 3], [0])).toBeNull();
  });
});

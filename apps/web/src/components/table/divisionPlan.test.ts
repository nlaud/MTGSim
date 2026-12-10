import { describe, expect, it } from 'vitest';
import { adjustPart, evenDivision, isValidDivision, remaining } from './divisionPlan';

describe('divisionPlan', () => {
  it('splits as evenly as it can, with the extra going to the first targets', () => {
    expect(evenDivision(5, 2)).toEqual([3, 2]);
    expect(evenDivision(4, 4)).toEqual([1, 1, 1, 1]);
  });

  it('has no division when a target would get nothing', () => {
    expect(evenDivision(1, 2)).toBeNull();
    expect(evenDivision(3, 0)).toBeNull();
  });

  it('never lets a part drop below 1', () => {
    expect(adjustPart([1, 3], 0, -1)).toEqual([1, 3]);
    expect(adjustPart([1, 3], 1, -1)).toEqual([1, 2]);
  });

  it('accepts only parts that add up to the total', () => {
    expect(remaining(4, [1, 2])).toBe(1);
    expect(isValidDivision(4, [1, 3])).toBe(true);
    expect(isValidDivision(4, [1, 2])).toBe(false);
    expect(isValidDivision(4, [0, 4])).toBe(false);
  });
});

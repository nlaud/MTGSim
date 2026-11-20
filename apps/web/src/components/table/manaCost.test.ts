import { describe, expect, it } from 'vitest';
import type { ManaCost } from '../../generated/ManaCost';
import { formatManaCost } from './manaCost';

const empty: ManaCost = {
  generic: 0,
  white: 0,
  blue: 0,
  black: 0,
  red: 0,
  green: 0,
  colorless: 0,
  hybrid: [],
  x: 0,
};

describe('formatManaCost', () => {
  it('writes hybrid symbols after the generic part', () => {
    expect(formatManaCost({ ...empty, generic: 1, hybrid: [['red', 'green']] })).toBe('{1}{R/G}');
  });

  it('writes X first and colors in the usual order', () => {
    expect(formatManaCost({ ...empty, x: 1, generic: 2, black: 2, white: 1 })).toBe(
      '{X}{2}{W}{B}{B}',
    );
  });

  it('writes a free cost as zero', () => {
    expect(formatManaCost(empty)).toBe('{0}');
  });
});

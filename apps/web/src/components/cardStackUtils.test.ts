import { describe, expect, it } from 'vitest';
import { formatCards } from './cardStackUtils';

describe('formatCards', () => {
  it('says "card" for one and "cards" for any other count', () => {
    expect(formatCards(1)).toBe('1 card');
    expect(formatCards('1')).toBe('1 card');
    expect(formatCards(0)).toBe('0 cards');
    expect(formatCards(11)).toBe('11 cards');
    expect(formatCards('1000')).toBe('1,000 cards');
  });
});

import { describe, expect, it } from 'vitest';
import { checkTypedCount, formatCards, formatShortQty } from './cardStackUtils';

describe('formatCards', () => {
  it('says "card" for one and "cards" for any other count', () => {
    expect(formatCards(1)).toBe('1 card');
    expect(formatCards('1')).toBe('1 card');
    expect(formatCards(0)).toBe('0 cards');
    expect(formatCards(11)).toBe('11 cards');
    expect(formatCards('1000')).toBe('1,000 cards');
  });
});

describe('formatShortQty', () => {
  it('writes counts up to 999,999 in full', () => {
    expect(formatShortQty('2')).toBe('2');
    expect(formatShortQty('999999')).toBe('999,999');
  });

  it('shortens bigger counts without rounding up', () => {
    expect(formatShortQty('1000000')).toBe('1M');
    expect(formatShortQty('1250000')).toBe('1.2M');
    expect(formatShortQty('999999999')).toBe('999M');
    expect(formatShortQty('99999999999999')).toBe('99.9T');
    expect(formatShortQty('1000000000000')).toBe('1T');
  });

  it('writes counts past the trillions in powers of ten', () => {
    expect(formatShortQty('1234567890123456789')).toBe('1.2e18');
  });
});

describe('checkTypedCount', () => {
  it('reads whole numbers with digit grouping, and an empty field as 1', () => {
    expect(checkTypedCount('1,000')).toEqual({ qty: '1000', error: null });
    expect(checkTypedCount('007')).toEqual({ qty: '7', error: null });
    expect(checkTypedCount('  ')).toEqual({ qty: '1', error: null });
  });

  it('says what is wrong with a count that is not a whole number of 1 or more', () => {
    expect(checkTypedCount('1.5').error).toBe('Enter a whole number, such as 3.');
    expect(checkTypedCount('abc').error).toBe('Enter a whole number, such as 3.');
    expect(checkTypedCount('-5').error).toBe('Enter a whole number, such as 3.');
    expect(checkTypedCount('0').error).toBe('Enter 1 or more.');
  });

  it('refuses more than the maximum', () => {
    expect(checkTypedCount('99', '5').error).toBe('There are only 5.');
    expect(checkTypedCount('5', '5')).toEqual({ qty: '5', error: null });
  });
});

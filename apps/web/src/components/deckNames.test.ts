import { describe, expect, it } from 'vitest';
import { newDeckName } from './deckNames';

describe('newDeckName', () => {
  it('numbers a new deck when the plain name is taken', () => {
    expect(newDeckName([])).toBe('New Deck');
    expect(newDeckName(['New Deck'])).toBe('New Deck 2');
    expect(newDeckName(['New Deck', 'New Deck 2', 'Bears'])).toBe('New Deck 3');
  });
});

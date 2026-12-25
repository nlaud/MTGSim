import { describe, expect, it } from 'vitest';
import { ringLevel, ringNotes } from './ringEmblem';

describe('ringEmblem', () => {
  it('unlocks one ability for each temptation, up to four', () => {
    expect([0, 1, 2, 3].map(ringLevel)).toEqual([1, 2, 3, 4]);
    for (const level of [1, 2, 3, 4]) {
      const notes = ringNotes(level);
      expect(notes).toHaveLength(level + 1);
      expect(notes.at(-1)).toMatch(new RegExp(`^${level.toString()}: `));
    }
    expect(ringNotes(3).join()).not.toContain('loses 3 life');
  });
});

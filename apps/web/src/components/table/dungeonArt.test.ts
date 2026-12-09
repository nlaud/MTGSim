import { describe, expect, it } from 'vitest';
import { dungeonArt } from './dungeonArt';
import { makeCardDetail } from './testGroups';

describe('dungeonArt', () => {
  const measured = '5c446a7f-0301-4343-b0df-146cf2db605b';

  it('gives the printing and the room boxes of a measured dungeon', () => {
    const card = { ...makeCardDetail('Test Mine'), oracleId: measured };
    const art = dungeonArt(card, 7);
    expect(art?.printingId).toBe(card.defaultPrintingId);
    expect(art?.boxes).toHaveLength(7);
  });

  it('draws a dungeon whose rooms were not measured, or whose rooms do not match', () => {
    expect(dungeonArt(makeCardDetail('Test Crypt'), 4)).toBeNull();
    expect(dungeonArt({ ...makeCardDetail('Test Mine'), oracleId: measured }, 5)).toBeNull();
    expect(dungeonArt(undefined, 7)).toBeNull();
  });
});

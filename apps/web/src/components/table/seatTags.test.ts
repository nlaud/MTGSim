import { describe, expect, it } from 'vitest';
import { seatTagsOf } from './seatTags';

describe('seatTagsOf', () => {
  const view = { players: [{ controlledBy: null }, { controlledBy: 0 }] };

  it('shows who controls a controlled player', () => {
    expect(seatTagsOf(view, 1, ['Ann', 'Bo']).map((t) => [t.kind, t.text])).toEqual([
      ['controlled', 'Controlled by Ann'],
    ]);
  });

  it('shows nothing for a player who is not controlled', () => {
    expect(seatTagsOf(view, 0, ['Ann', 'Bo'])).toEqual([]);
  });

  it('shows a crown on the monarch only', () => {
    const crowned = { ...view, monarch: 0 };
    expect(seatTagsOf(crowned, 0, ['Ann', 'Bo']).map((t) => t.kind)).toEqual(['monarch']);
    expect(seatTagsOf(crowned, 0, ['Ann', 'Bo'])[0]?.text).toContain('Monarch');
    expect(seatTagsOf(crowned, 1, ['Ann', 'Bo']).map((t) => t.kind)).toEqual(['controlled']);
  });

  it('shows the initiative tag only on the holder', () => {
    const holder = { ...view, initiative: 1 };
    expect(seatTagsOf(holder, 0, ['Ann', 'Bo'])).toEqual([]);
    expect(seatTagsOf(holder, 1, ['Ann', 'Bo']).map((t) => t.kind)).toEqual([
      'controlled',
      'initiative',
    ]);
    expect(seatTagsOf(holder, 1, ['Ann', 'Bo'])[1]?.text).toContain('Initiative');
  });
});

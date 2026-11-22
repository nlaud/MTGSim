import { describe, expect, it } from 'vitest';
import type { Ability } from '../../generated/Ability';
import type { GroupView } from '../../generated/GroupView';
import { sagaChapterCount, tileBadges } from './tileBadges';
import { permanent } from './testGroups';

function chapter(n: number | null): Ability {
  return {
    triggered: {
      trigger: {
        event: {
          event: { sagaChapter: { saga: 'selfRef', chapter: n } },
          one_or_more: false,
        },
      },
      effects: [],
      optional: false,
      interveningIf: null,
      limit: null,
    },
  };
}

describe('sagaChapterCount', () => {
  it('is the highest chapter among the abilities', () => {
    expect(sagaChapterCount([chapter(1), chapter(3), chapter(2), { keyword: 'flying' }])).toBe(3);
  });

  it('is null for a permanent without chapters', () => {
    expect(sagaChapterCount([{ keyword: 'flying' }])).toBeNull();
    expect(sagaChapterCount([chapter(null)])).toBeNull();
  });
});

describe('tileBadges', () => {
  it('shows the defense of a battle and its protector', () => {
    const battle = permanent(1, 'b', { counters: { defense: '4' }, protector: 1 });
    expect(tileBadges(battle).map((b) => [b.kind, b.text])).toEqual([
      ['defense', 'Defense 4'],
      ['protector', 'Prot Seat 2'],
    ]);
  });

  it('shows the lore of a Saga with its chapter when the chapters are known', () => {
    const view = {
      ...permanent(1, 's', { counters: { lore: '2' } }),
      state: {
        ...permanent(1, 's', { counters: { lore: '2' } }).state,
        abilities: [chapter(1), chapter(2), chapter(3)],
      },
    } as unknown as GroupView;
    const [badge] = tileBadges(view);
    expect(badge?.text).toBe('Lore 2/3');
    expect(badge?.title).toBe('Chapter 2 of 3');
  });

  it('falls back to the lore count without chapters', () => {
    const [badge] = tileBadges(permanent(1, 's', { counters: { lore: '2' } }));
    expect(badge?.text).toBe('Lore 2');
  });

  it('says who owns a permanent that another player controls', () => {
    const stolen = permanent(1, 'c', { owner: 0, controller: 1 });
    const [badge] = tileBadges(stolen);
    expect(badge?.kind).toBe('control');
    expect(badge?.title).toBe('Seat 2 controls this. Seat 1 owns it.');
  });

  it('has no badge for a plain permanent', () => {
    expect(tileBadges(permanent(1, 'c'))).toEqual([]);
  });
});

import { describe, expect, it } from 'vitest';
import type { Ability } from '../../generated/Ability';
import type { GroupView } from '../../generated/GroupView';
import { sagaChapterCount, stationThresholds, tileBadges } from './tileBadges';
import { makeGroupView, makeObjectViewState, permanent } from './testGroups';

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

describe('tileBadges for merged permanents', () => {
  it('names how many cards the permanent is made of', () => {
    const group = makeGroupView(1, {
      state: makeObjectViewState({
        merged: [
          { kind: 'card', value: 'a' },
          { kind: 'card', value: 'b' },
        ],
      }),
    });
    const badge = tileBadges(group).find((b) => b.kind === 'merged');
    expect(badge?.text).toBe('Merged 3');
  });
});

describe('tileBadges', () => {
  it('shows stun and shield counters with titles that explain them', () => {
    const badges = tileBadges(permanent(1, 'x', { counters: { stun: '2', shield: '1' } }));
    expect(badges.map((b) => [b.kind, b.text, b.title])).toEqual([
      ['stun', 'Stun 2', 'Stun counters: 2, removed instead of untapping'],
      ['shield', 'Shield 1', 'Shield counters: 1, removed instead of damage or destruction'],
    ]);
  });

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

  it('shows the sector designation of a creature', () => {
    const creature = permanent(1, 'c', { sector: 1 });
    expect(tileBadges(creature)).toEqual([{ kind: 'sector', text: 'Beta', title: 'Sector Beta' }]);
  });

  it('has no badge for a plain permanent', () => {
    expect(tileBadges(permanent(1, 'c'))).toEqual([]);
  });
});

describe('Case, station and preparation badges', () => {
  it('marks a solved Case', () => {
    const badges = tileBadges(permanent(1, 'case', { solved: true }));
    expect(badges.map((b) => [b.kind, b.text])).toEqual([['solved', 'Solved']]);
  });

  it('marks a prepared permanent', () => {
    const badges = tileBadges(permanent(1, 'p', { prepared: true }));
    expect(badges.map((b) => [b.kind, b.text])).toEqual([['prepared', 'Prepared']]);
  });

  it('shows what a permanent chose and the card it noted', () => {
    const badges = tileBadges(
      makeGroupView(1, {
        state: makeObjectViewState({ chosenText: 'Blue', notedCardName: 'Test Bear' }),
      }),
    );
    expect(badges.map((b) => [b.kind, b.text])).toEqual([
      ['chosen', 'Chosen: Blue'],
      ['chosen', 'Noted: Test Bear'],
    ]);
  });

  it('shows charge counters against the last station symbol', () => {
    const symbol = (min: number): Ability => ({
      static: {
        filter: 'selfRef',
        modifications: [],
        condition: { counterRange: { counter: 'charge', min, max: null } },
        replacement: null,
      },
    });
    expect(stationThresholds([symbol(8), symbol(3), { keyword: 'flying' }])).toEqual([3, 8]);
    const ship = permanent(1, 'ship', { counters: { charge: '4' } });
    expect(tileBadges(ship).map((b) => [b.kind, b.text])).toEqual([['charge', 'Charge 4']]);
  });

  it('shows the lit numbers of an Attraction', () => {
    const badges = tileBadges(permanent(1, 'attr', { attractionLights: [2, 6] }));
    expect(badges).toEqual([{ kind: 'lights', text: 'Lights 2, 6', title: 'Lit numbers: 2, 6' }]);
  });
});

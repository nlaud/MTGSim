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

  it('names the pair of a creature that is paired', () => {
    const paired = permanent(1, 'x', { paired: { with: 2, seat: 0, number: 1 } });
    expect(tileBadges(paired).map((b) => [b.kind, b.text])).toEqual([['pair', 'Pair 2']]);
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

describe('tileBadges for keyword actions', () => {
  it('shows who goaded a creature', () => {
    const goaded = makeGroupView(1, { state: makeObjectViewState({ goadedBy: [0, 2] }) });
    const badge = tileBadges(goaded).find((b) => b.kind === 'goaded');
    expect(badge?.text).toBe('Goaded');
    expect(badge?.title).toContain('Goaded by Seat 1 and Seat 3');
  });

  it('counts the regeneration shields of a permanent', () => {
    const one = makeGroupView(1, { state: makeObjectViewState({ regenerationShields: 1 }) });
    const two = makeGroupView(2, { state: makeObjectViewState({ regenerationShields: 2 }) });
    expect(tileBadges(one).find((b) => b.kind === 'regen')?.text).toBe('Regen');
    expect(tileBadges(two).find((b) => b.kind === 'regen')?.text).toBe('Regen 2');
    expect(tileBadges(makeGroupView(3)).some((b) => b.kind === 'regen')).toBe(false);
  });

  it('shows detained, monstrous, and exerted badges', () => {
    const perm = makeGroupView(1, {
      state: makeObjectViewState({
        detained: true,
        monstrous: true,
        saddled: true,
        exertedBy: [1],
      }),
    });
    const kinds = tileBadges(perm).map((b) => b.kind);
    expect(kinds).toContain('detained');
    expect(kinds).toContain('monstrous');
    expect(kinds).toContain('saddled');
    expect(kinds).toContain('exerted');
    expect(tileBadges(perm).find((b) => b.kind === 'exerted')?.title).toBe(
      "This permanent does not untap during Seat 2's next untap step.",
    );
  });

  it('shows the cost to turn a face-down permanent face up only to a player who knows it', () => {
    const known = makeGroupView(1, {
      state: makeObjectViewState({
        faceDown: true,
        turnUpCosts: [
          [
            {
              mana: {
                generic: 1,
                white: 0,
                blue: 0,
                black: 0,
                red: 0,
                green: 1,
                colorless: 0,
                hybrid: [],
                phyrexian: [],
                snow: 0,
                x: 0,
              },
            },
          ],
        ],
      }),
    });
    const hidden = makeGroupView(2, { state: makeObjectViewState({ faceDown: true }) });
    expect(tileBadges(known).find((b) => b.kind === 'turn-up')?.text).toBe('Turn up {1}{G}');
    expect(tileBadges(hidden).some((b) => b.kind === 'turn-up')).toBe(false);
  });

  it('names a cost to turn up that is not mana', () => {
    const known = makeGroupView(1, {
      state: makeObjectViewState({
        faceDown: true,
        turnUpCosts: [[{ handCard: { filter: { hasSubtype: 'Spirit' }, action: 'discard' } }]],
      }),
    });
    expect(tileBadges(known).find((b) => b.kind === 'turn-up')?.text).toBe(
      'Turn up: discard a Spirit card',
    );
  });

  it('counts the cards that haunt a permanent', () => {
    const texts = [[4], [4, 5]].map((hauntedBy) =>
      tileBadges(makeGroupView(1, { state: makeObjectViewState({ hauntedBy }) }))
        .filter((b) => b.kind === 'haunted')
        .map((b) => b.text),
    );
    expect(texts).toEqual([['Haunted'], ['Haunted x2']]);
  });

  it('counts the cards that are encoded on a permanent', () => {
    const texts = [[4], [4, 5]].map((encodedBy) =>
      tileBadges(makeGroupView(1, { state: makeObjectViewState({ encodedBy }) }))
        .filter((b) => b.kind === 'encoded')
        .map((b) => b.text),
    );
    expect(texts).toEqual([['Encoded'], ['Encoded x2']]);
  });
});

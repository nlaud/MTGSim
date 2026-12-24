import { describe, expect, it } from 'vitest';
import type { Ability } from '../../generated/Ability';
import type { KeywordQuality } from '../../generated/KeywordQuality';
import type { KeywordAbility } from '../../generated/KeywordAbility';
import { keywordLabel, keywordMarks, markTitle } from './keywordLabels';
import { makeGroupView, makeObjectViewState } from './testGroups';

const keyword = (part: Partial<KeywordAbility> & Pick<KeywordAbility, 'kind'>): KeywordAbility => ({
  quality: null,
  value: null,
  cost: [],
  ...part,
});

const protection = (color: 'black' | 'red'): Ability => ({
  keywordWith: keyword({ kind: 'protection', quality: { filter: { color } } }),
});

const marksOf = (state: Parameters<typeof makeObjectViewState>[0]) =>
  keywordMarks(makeGroupView(1, { state: makeObjectViewState(state) }));

describe('keywordLabel', () => {
  it('names what bands with other joins', () => {
    const quality = { filter: { hasSubtype: 'Wolf' } };
    expect(keywordLabel(keyword({ kind: 'bandsWithOther', quality }))).toBe(
      'Bands with other Wolves',
    );
    const legends = { filter: { and: [{ hasSupertype: 'legendary' }, { hasType: 'creature' }] } };
    expect(
      keywordLabel(keyword({ kind: 'bandsWithOther', quality: legends as KeywordQuality })),
    ).toBe('Bands with other legendary creatures');
  });

  it('names the quality of protection and hexproof', () => {
    expect(
      keywordLabel(keyword({ kind: 'protection', quality: { filter: { color: 'black' } } })),
    ).toBe('Protection from black');
    expect(
      keywordLabel(keyword({ kind: 'protection', quality: { filter: { hasType: 'creature' } } })),
    ).toBe('Protection from creatures');
    expect(keywordLabel(keyword({ kind: 'protection', quality: 'everything' }))).toBe(
      'Protection from everything',
    );
    expect(
      keywordLabel(
        keyword({
          kind: 'hexproof',
          quality: {
            filter: {
              propertyCompare: { prop: 'colors', cmp: 'greaterOrEqual', value: { fixed: '2' } },
            },
          },
        }),
      ),
    ).toBe('Hexproof from multicolored');
  });

  it('names each landwalk by its land', () => {
    const walk = (filters: Extract<KeywordAbility['quality'], { filter: unknown }>['filter'][]) =>
      keywordLabel(
        keyword({
          kind: 'landwalk',
          quality: { filter: { and: [{ hasType: 'land' }, ...filters] } },
        }),
      );
    expect(walk([{ hasSubtype: 'Island' }])).toBe('Islandwalk');
    expect(walk([{ hasSupertype: 'legendary' }])).toBe('Legendary landwalk');
    expect(walk([{ not: { hasSupertype: 'basic' } }])).toBe('Nonbasic landwalk');
    expect(walk([{ hasSupertype: 'snow' }, { hasSubtype: 'Swamp' }])).toBe('Snow swampwalk');
  });

  it('names the cost of ward', () => {
    expect(keywordLabel(keyword({ kind: 'ward', cost: [{ payLife: { fixed: '3' } }] }))).toBe(
      'Ward - Pay 3 life',
    );
    expect(keywordLabel(keyword({ kind: 'ward', cost: [{ genericMana: { fixed: '2' } }] }))).toBe(
      'Ward {2}',
    );
    expect(keywordLabel(keyword({ kind: 'ward', cost: [{ discardCard: { fixed: '1' } }] }))).toBe(
      'Ward - Discard a card',
    );
  });
});

describe('keywordMarks', () => {
  it('gives each keyword one mark with every form of it', () => {
    const marks = marksOf({
      effectiveKeywords: ['flying', 'flash'],
      abilities: [protection('black'), protection('red'), protection('black')],
    });
    expect(marks.map((mark) => mark.kind)).toEqual(['flying', 'protection']);
    expect(marks[1]?.colors).toEqual(['black', 'red']);
    expect(marks[1] && markTitle(marks[1])).toBe('Protection from black, protection from red');
  });

  it('counts keyword counters on the mark of their keyword', () => {
    const [mark] = marksOf({
      effectiveKeywords: ['firstStrike'],
      counters: { 'keyword:first strike': '2' },
    });
    expect(mark && markTitle(mark)).toBe('First strike (2 first strike counters)');
  });

  it('leaves out keywords that only matter while a card is cast', () => {
    expect(marksOf({ effectiveKeywords: ['stickerKicker', 'kicker', 'cycling'] })).toEqual([]);
  });

  it('shows the ward of a cloaked permanent to everybody', () => {
    const [mark] = marksOf({ kind: null, faceDown: true, faceDownWard: true });
    expect(mark && markTitle(mark)).toBe('Ward {2}');
  });
});

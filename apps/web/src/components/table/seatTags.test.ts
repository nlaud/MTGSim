import { describe, expect, it } from 'vitest';
import type { KeywordAbility } from '../../generated/KeywordAbility';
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

  it("shows who has the city's blessing", () => {
    const blessed = { players: [{ controlledBy: null, citysBlessing: true }] };
    expect(seatTagsOf(blessed, 0, ['Ann']).map((t) => t.text)).toEqual(["City's blessing"]);
  });

  it('shows who has an enduring story', () => {
    const storied = { players: [{ controlledBy: null, enduringStory: true }] };
    expect(seatTagsOf(storied, 0, ['Ann']).map((t) => t.text)).toEqual(['Enduring story']);
  });

  it('shows the speed of a player who has one', () => {
    const texts = (speed: number | null) =>
      seatTagsOf({ players: [{ controlledBy: null, speed }] }, 0, ['Ann']).map((t) => t.text);
    expect(texts(null)).toEqual([]);
    expect(texts(1)).toEqual(['Speed 1']);
    expect(texts(4)).toEqual(['Max speed']);
  });

  it('tells that a player casts no more spells', () => {
    const silenced = { players: [{ controlledBy: null, castsNoMoreSpells: true }] };
    expect(seatTagsOf(silenced, 0, ['Ann']).map((t) => t.text)).toEqual(['Casts no spells']);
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

describe('seatTagsOf for keywords and Auras of a player', () => {
  const playerKeywords: KeywordAbility[][] = [
    [],
    [
      { kind: 'hexproof', quality: { filter: { color: 'red' } }, value: null, cost: [] },
      { kind: 'shroud', quality: null, value: null, cost: [] },
    ],
  ];
  const view = {
    players: [{ controlledBy: null }, { controlledBy: null }],
    playerKeywords,
  };

  it('names each keyword of the player', () => {
    expect(seatTagsOf(view, 0, ['Ann', 'Bo'])).toEqual([]);
    expect(seatTagsOf(view, 1, ['Ann', 'Bo']).map((t) => t.title)).toEqual([
      'Bo has hexproof from red',
      'Bo has shroud',
    ]);
  });

  it('names each Aura that enchants the player once, with how many there are', () => {
    const tags = seatTagsOf(view, 0, ['Ann', 'Bo'], ['Test Hex', 'Test Hex', 'Test Bind']);
    expect(tags.map((t) => t.text)).toEqual(['✦ Test Hex x2', '✦ Test Bind']);
    expect(tags[0]?.title).toBe('Ann is enchanted by Test Hex x2');
  });
});

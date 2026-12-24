import { describe, expect, it } from 'vitest';
import { cardImageUrl } from '../../api';
import type { CardType } from '../../generated/CardType';
import type { GroupView } from '../../generated/GroupView';
import { makeCardDetail, makeGroupView, makeObjectViewState, tokenGroup } from './testGroups';
import type { LayerTraceStep } from '../../generated/LayerTraceStep';
import { activeEffects, getGroupCardInfo, tokenArtKey, turnOrderLabel, zoomUrls } from './types';

describe('getGroupCardInfo power and toughness', () => {
  it('shows the printed numbers when nothing changed them', () => {
    expect(getGroupCardInfo(tokenGroup({}), {}).powerToughness).toBe('3/3');
  });

  it('adds until end of turn changes and counters', () => {
    const group = tokenGroup({ effectivePower: 8, effectiveToughness: 8, counters: { p1P1: '2' } });
    expect(getGroupCardInfo(group, {}).powerToughness).toBe('8/8');
  });
});

describe('getGroupCardInfo of a land that is a creature', () => {
  const detail = makeCardDetail('Test Land', { typeLine: 'Land' });
  const shown = (cardTypes: CardType[]) =>
    getGroupCardInfo(
      makeGroupView(1, {
        state: makeObjectViewState({
          kind: { kind: 'card', value: detail.oracleId },
          cardTypes,
          typesInPlay: true,
          effectivePower: 3,
          effectiveToughness: 3,
        }),
      }),
      { [detail.oracleId]: detail },
    ).powerToughness;

  it('shows its power and toughness only while it is a creature', () => {
    expect(shown(['land', 'creature'])).toBe('3/3');
    expect(shown(['land'])).toBeNull();
  });
});

describe('getGroupCardInfo token art', () => {
  it('uses the printing found for the token definition', () => {
    const group = tokenGroup({});
    const kind = group.state.kind;
    if (kind?.kind !== 'token') throw new Error('expected a token');
    const art = { [tokenArtKey(kind.value)]: 'elephant-printing' };
    expect(getGroupCardInfo(group, {}, art).printingId).toBe('elephant-printing');
  });

  it('has no printing before the art is found, or when none fits', () => {
    expect(getGroupCardInfo(tokenGroup({}), {}).printingId).toBeNull();
  });
});

describe('getGroupCardInfo damage', () => {
  it('reports the damage marked this turn', () => {
    expect(getGroupCardInfo(tokenGroup({ markedDamage: 2 }), {}).damage).toBe(2);
  });
});

describe('getGroupCardInfo faces', () => {
  const face = (faceIndex: number, name: string, typeLine: string, power: string | null) => ({
    faceIndex,
    name,
    manaCost: '',
    typeLine,
    oracleText: '',
    power,
    toughness: power,
    loyalty: null,
    colorIndicator: [],
    defense: null,
  });
  const detail = makeCardDetail('Test Day // Test Night', {
    oracleId: 'two-faced',
    typeLine: 'Creature - Human // Creature - Werewolf',
    defaultPrintingId: 'printing',
    power: '2',
    toughness: '2',
    faces: [
      face(0, 'Test Day', 'Creature - Human', '2'),
      face(1, 'Test Night', 'Creature - Werewolf', '4'),
    ],
  });
  const cardGroup = (currentFace: number): GroupView => {
    const group = tokenGroup({ currentFace });
    group.state.kind = { kind: 'card', value: 'two-faced' };
    return group;
  };

  it('shows the face that is up', () => {
    const front = getGroupCardInfo(cardGroup(0), { 'two-faced': detail });
    expect(front).toMatchObject({ name: 'Test Day', faceIndex: 0, powerToughness: '2/2' });
    const back = getGroupCardInfo(cardGroup(1), { 'two-faced': detail });
    expect(back).toMatchObject({ name: 'Test Night', faceIndex: 1, powerToughness: '4/4' });
  });
});

describe('turnOrderLabel', () => {
  it('says who is on the play and on the draw in a two-player game', () => {
    expect(turnOrderLabel(1, 1, 2)).toBe('1st, on the play');
    expect(turnOrderLabel(0, 1, 2)).toBe('2nd, on the draw');
  });

  it('counts places from the first seat in a bigger game', () => {
    expect(turnOrderLabel(2, 2, 4)).toBe('1st');
    expect(turnOrderLabel(0, 2, 4)).toBe('3rd');
    expect(turnOrderLabel(1, 2, 4)).toBe('4th');
  });
});

describe('activeEffects', () => {
  const step = (over: Partial<LayerTraceStep>): LayerTraceStep => ({
    layer: 'pt7cModify',
    effectId: null,
    sourceGroup: 2,
    sourceName: 'Synthetic Aura',
    timestamp: 1n,
    characteristic: 'Pt7cModify',
    valueAfter: '2/2',
    duration: 'whileSourceOnBattlefield',
    grantedKeywords: [],
    ...over,
  });
  const base = step({ layer: 'copy', characteristic: 'base', duration: null, sourceName: 'Bear' });
  const counters = step({
    characteristic: 'Counters (+1/+1 / -1/-1)',
    sourceName: 'Counters',
    valueAfter: '3/3',
    duration: null,
  });
  const info = (group: GroupView) => getGroupCardInfo(group, {});

  it('does not call a +1/+1 counter a change until end of turn', () => {
    const group = tokenGroup({
      effectivePower: 3,
      effectiveToughness: 3,
      counters: { p1P1: '1' },
      trace: [base, counters],
    });
    expect(activeEffects(group, info(group))).toEqual(['1 +1/+1 counter']);
  });

  it('says where a change lasting as long as an aura stays comes from', () => {
    const aura = step({ valueAfter: '4/4' });
    const group = tokenGroup({ effectivePower: 4, effectiveToughness: 4, trace: [base, aura] });
    expect(activeEffects(group, info(group))).toEqual(['+2/+2 from Synthetic Aura']);
  });

  it('says what types an effect gives, and that a creature is suspected', () => {
    const types = step({ layer: 'type', characteristic: 'Types', duration: 'indefinite' });
    const group = tokenGroup({
      cardTypes: ['creature', 'artifact'],
      supertypes: [],
      subtypes: ['Borg'],
      suspected: true,
      trace: [base, types],
    });
    expect(activeEffects(group, info(group))).toEqual([
      'Is now: Artifact Creature - Borg',
      'Suspected: has menace and cannot block',
    ]);
  });

  it('keeps until end of turn for effects that end then', () => {
    const pump = step({ valueAfter: '4/4', duration: 'untilEndOfTurn', sourceName: 'Spell' });
    const group = tokenGroup({ effectivePower: 4, effectiveToughness: 4, trace: [base, pump] });
    expect(activeEffects(group, info(group))).toEqual(['+2/+2 until end of turn']);
  });

  it('says what a copy copies, not a change to its power and toughness', () => {
    const printed = step({
      layer: 'copy',
      characteristic: 'base',
      duration: null,
      valueAfter: '0/0',
    });
    const copy = step({ layer: 'copy', characteristic: 'Copy', valueAfter: '2/2' });
    const pump = step({ valueAfter: '3/3', duration: 'untilEndOfTurn', sourceName: 'Spell' });
    const group = tokenGroup({
      effectivePower: 3,
      effectiveToughness: 3,
      trace: [printed, copy, pump],
    });
    const name = info(group).name;
    expect(activeEffects(group, info(group))).toEqual([
      `Copy of ${name}`,
      '+1/+1 until end of turn',
    ]);
  });

  it('names where a granted keyword comes from', () => {
    const grant = step({
      layer: 'ability',
      valueAfter: '[lifelink]',
      grantedKeywords: [{ kind: 'lifelink', quality: null, value: null, cost: [] }],
    });
    const group = tokenGroup({ effectiveKeywords: ['lifelink'], trace: [base, grant] });
    expect(activeEffects(group, info(group))).toEqual(['Lifelink from Synthetic Aura']);
  });
});

describe('zoomUrls', () => {
  const face = (name: string) =>
    ({ name, typeLine: 'Creature', power: null, toughness: null }) as never;
  const detailWith = (layout: string, faces: number) =>
    makeCardDetail('Invented Card', {
      layout,
      faces: Array.from({ length: faces }, (_, i) => face(`Face ${i.toString()}`)),
    });
  const urlsFor = (layout: string, faces: number, currentFace = 0) => {
    const detail = detailWith(layout, faces);
    const group = makeGroupView(1, {
      state: makeObjectViewState({ kind: { kind: 'card', value: detail.oracleId }, currentFace }),
    });
    return zoomUrls(getGroupCardInfo(group, { [detail.oracleId]: detail }));
  };

  it('shows both faces of a transforming or modal double-faced card, the face that is up first', () => {
    const printing = 'invented-card-printing-id';
    expect(urlsFor('transform', 2)).toEqual([
      cardImageUrl(printing, 0, 'display'),
      cardImageUrl(printing, 1, 'display'),
    ]);
    expect(urlsFor('modal_dfc', 2, 1)).toEqual([
      cardImageUrl(printing, 1, 'display'),
      cardImageUrl(printing, 0, 'display'),
    ]);
  });

  it('shows one image for a card that prints on one image', () => {
    expect(urlsFor('normal', 0)).toHaveLength(1);
    expect(urlsFor('split', 2)).toHaveLength(1);
    expect(urlsFor('adventure', 2)).toHaveLength(1);
    expect(urlsFor('flip', 2)).toHaveLength(1);
  });

  it('shows nothing for a card with no printing', () => {
    expect(zoomUrls(getGroupCardInfo(tokenGroup({}), {}))).toEqual([]);
  });
});

import { describe, expect, it } from 'vitest';
import type { CardType } from '../../generated/CardType';
import type { BattlefieldCharacteristics } from '../../generated/BattlefieldCharacteristics';
import type { FullView } from '../../generated/FullView';
import type { TokenDef } from '../../generated/TokenDef';
import { laneOf } from './lanes';
import { makeCardDetail, makeGroupView, makeObjectState, makeObjectViewState } from './testGroups';
import { withCharacteristicsInPlay } from './typesInPlay';

const cache = {
  'rig-id': makeCardDetail('Test Rig', { typeLine: 'Artifact - Vehicle' }),
  'god-id': makeCardDetail('Test God', { typeLine: 'Legendary Enchantment Creature - God' }),
  'meadow-id': makeCardDetail('Test Meadow', { typeLine: 'Land' }),
  'idol-id': makeCardDetail('Test Idol', { typeLine: 'Artifact' }),
};

function seen(id: string, cardTypes: CardType[]) {
  return makeGroupView(1, {
    state: makeObjectViewState({
      kind: { kind: 'card', value: id },
      cardTypes,
      typesInPlay: true,
    }),
  });
}

describe('the lane of a permanent', () => {
  it('puts a Vehicle in the creature lane while it is a creature, and back after', () => {
    expect(laneOf(seen('rig-id', ['artifact']), cache)).toBe('others');
    expect(laneOf(seen('rig-id', ['artifact', 'creature']), cache)).toBe('creatures');
    expect(laneOf(seen('rig-id', ['artifact']), cache)).toBe('others');
  });

  it('keeps a God that is not a creature out of the creature lane', () => {
    expect(laneOf(seen('god-id', ['enchantment']), cache)).toBe('others');
    expect(laneOf(seen('god-id', ['enchantment', 'creature']), cache)).toBe('creatures');
  });

  it('puts a land that is also a creature with the creatures', () => {
    expect(laneOf(seen('meadow-id', ['land']), cache)).toBe('lands');
    expect(laneOf(seen('meadow-id', ['land', 'creature']), cache)).toBe('creatures');
  });

  it('leaves a noncreature artifact in its row', () => {
    expect(laneOf(seen('idol-id', ['artifact']), cache)).toBe('others');
  });

  it('uses the types in play even when the permanent has none', () => {
    expect(laneOf(seen('god-id', []), cache)).toBe('others');
  });

  it('moves a Vehicle token to the creature lane when it is crewed', () => {
    const token: TokenDef = {
      name: 'Test Skiff',
      cardTypes: ['artifact'],
      supertypes: [],
      subtypes: ['Vehicle'],
      colors: [],
      power: 3,
      toughness: 3,
      keywords: [],
      abilities: [],
      manaCost: null,
      source: 'maker-oracle-id',
    };
    const plain = makeGroupView(1, {
      state: makeObjectViewState({
        kind: { kind: 'token', value: token },
        cardTypes: ['artifact'],
        typesInPlay: true,
      }),
    });
    const crewed = makeGroupView(1, {
      state: makeObjectViewState({
        kind: { kind: 'token', value: token },
        cardTypes: ['artifact', 'creature'],
        typesInPlay: true,
      }),
    });
    expect(laneOf(plain, {})).toBe('others');
    expect(laneOf(crewed, {})).toBe('creatures');
  });

  it('falls back to the card types when the view sent none', () => {
    const group = makeGroupView(1, {
      state: makeObjectViewState({ kind: { kind: 'card', value: 'god-id' } }),
    });
    expect(laneOf(group, cache)).toBe('creatures');
  });

  it('gives a Sandbox permanent the types the game sent beside it', () => {
    const group = {
      id: 7,
      qty: '1',
      pinned: false,
      state: makeObjectState({ kind: { kind: 'card', value: 'rig-id' } }),
    };
    const view = {
      battlefield: [group],
      battlefieldCharacteristics: [inPlay(7, { cardTypes: ['artifact', 'creature'] })],
    } as unknown as FullView;
    const shown = withCharacteristicsInPlay(view).battlefield[0];
    expect(shown).toBeDefined();
    if (shown) expect(laneOf(shown, cache)).toBe('creatures');
    expect(laneOf(group, cache)).toBe('others');
  });

  it('gives a Sandbox copy the power and toughness it copied', () => {
    const group = {
      id: 8,
      qty: '1',
      pinned: false,
      state: makeObjectState({ kind: { kind: 'card', value: 'rig-id' } }),
    };
    const view = {
      battlefield: [group],
      battlefieldCharacteristics: [
        inPlay(8, { cardTypes: ['creature'], effectivePower: 2, effectiveToughness: 2 }),
      ],
    } as unknown as FullView;
    const shown = withCharacteristicsInPlay(view).battlefield[0];
    expect(shown?.state).toMatchObject({ effectivePower: 2, effectiveToughness: 2 });
  });
});

/** The characteristics in play of one Sandbox permanent, with empty defaults. */
function inPlay(
  groupId: number,
  values: Partial<BattlefieldCharacteristics>,
): BattlefieldCharacteristics {
  return {
    groupId,
    cardTypes: [],
    supertypes: [],
    subtypes: [],
    colors: [],
    effectivePower: null,
    effectiveToughness: null,
    effectiveKeywords: [],
    abilities: [],
    trace: [],
    ...values,
  };
}

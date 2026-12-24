import { describe, expect, it } from 'vitest';
import type { CardDetail } from '../../generated/CardDetail';
import type { Group } from '../../generated/Group';
import type { TokenDef } from '../../generated/TokenDef';
import { activeEffects, copiedArtSource, getGroupCardInfo, tokenArtKey } from './types';
import { makeCardDetail, makeGroupView, makeObjectState, makeObjectViewState } from './testGroups';

const cache: Record<string, CardDetail> = {
  clone: makeCardDetail('Test Clone'),
  bear: makeCardDetail('Test Bear'),
  wolf: makeCardDetail('Test Wolf'),
};

function copyView(artSource: GroupArt | undefined, faceDown = false) {
  return makeGroupView(1, {
    state: makeObjectViewState({
      kind: faceDown ? null : { kind: 'card', value: 'clone' },
      faceDown,
      ...(artSource ? { artSource } : {}),
    }),
  });
}

type GroupArt = NonNullable<ReturnType<typeof makeObjectViewState>['artSource']>;

describe('the art of a copy', () => {
  it('shows its own art when it copies nothing', () => {
    const info = getGroupCardInfo(copyView(undefined), cache);
    expect(info.printingId).toBe('test-clone-printing-id');
  });

  it('shows the art of the object it copies', () => {
    const view = copyView({ kind: 'card', value: { oracleId: 'bear', face: 0 } });
    expect(getGroupCardInfo(view, cache).printingId).toBe('test-bear-printing-id');
  });

  it('shows the name of the object it copies', () => {
    const view = copyView({ kind: 'card', value: { oracleId: 'bear', face: 0 } });
    expect(getGroupCardInfo(view, cache).name).toBe('Test Bear');
    expect(getGroupCardInfo(copyView(undefined), cache).name).toBe('Test Clone');
  });

  it('shows the name the game says a permanent has now', () => {
    const card = copyView({ kind: 'card', value: { oracleId: 'bear', face: 0 } });
    card.state.currentName = 'Test Bear the Renamed';
    expect(getGroupCardInfo(card, cache).name).toBe('Test Bear the Renamed');
  });

  it('shows the art of the latest copied object when the view changes to another copy', () => {
    const second = copyView({ kind: 'card', value: { oracleId: 'wolf', face: 1 } });
    const info = getGroupCardInfo(second, cache);
    expect(info.printingId).toBe('test-wolf-printing-id');
    expect(info.faceIndex).toBe(1);
  });

  it('shows no art, not its own, while the copied card is still loading', () => {
    const view = copyView({ kind: 'card', value: { oracleId: 'unloaded', face: 0 } });
    expect(getGroupCardInfo(view, cache).printingId).toBeNull();
  });

  it('shows the art of a copied token', () => {
    const token: TokenDef = {
      name: 'Test Spirit',
      cardTypes: ['creature'],
      supertypes: [],
      subtypes: ['Spirit'],
      colors: [],
      power: 1,
      toughness: 1,
      keywords: [],
      abilities: [],
      manaCost: null,
      source: null,
    };
    const view = copyView({ kind: 'token', value: token });
    const tokenArt = { [tokenArtKey(token)]: 'test-spirit-printing' };
    expect(getGroupCardInfo(view, cache, tokenArt).printingId).toBe('test-spirit-printing');
  });

  it('shows a token copy with the art of the object it copies', () => {
    const token: TokenDef = {
      name: 'Test Bear',
      cardTypes: ['creature'],
      supertypes: [],
      subtypes: [],
      colors: [],
      power: 2,
      toughness: 2,
      keywords: [],
      abilities: [],
      manaCost: null,
      source: 'clone',
      copyArt: { kind: 'card', value: { oracleId: 'bear', face: 0 } },
    };
    const view = makeGroupView(2, {
      state: makeObjectViewState({ kind: { kind: 'token', value: token } }),
    });
    expect(getGroupCardInfo(view, cache).printingId).toBe('test-bear-printing-id');
  });

  it('shows no copied art on a face-down permanent', () => {
    const info = getGroupCardInfo(copyView(undefined, true), cache);
    expect(info.printingId).toBeNull();
  });
});

function tokenDef(overrides: Partial<TokenDef> = {}): TokenDef {
  return {
    name: 'Test Bear',
    cardTypes: ['creature'],
    supertypes: [],
    subtypes: [],
    colors: [],
    power: 2,
    toughness: 2,
    keywords: [],
    abilities: [],
    manaCost: null,
    source: 'clone',
    ...overrides,
  };
}

function tokenGroup(token: TokenDef, qty = '1') {
  return makeGroupView(3, {
    qty,
    state: makeObjectViewState({ kind: { kind: 'token', value: token } }),
  });
}

describe('the art of a token copy', () => {
  const bearArt = { kind: 'card', value: { oracleId: 'bear', face: 0 } } as const;

  it('shows the name a token has now when an effect made it a copy', () => {
    const view = tokenGroup(tokenDef());
    expect(getGroupCardInfo(view, cache).name).toBe('Test Bear');
    view.state.currentName = 'Test Wolf';
    expect(getGroupCardInfo(view, cache).name).toBe('Test Wolf');
  });

  it('shows the copied art when the game sends a null art source for the token', () => {
    const view = tokenGroup(tokenDef({ copyArt: bearArt }));
    const state = { ...view.state, artSource: null } as unknown as typeof view.state;
    const info = getGroupCardInfo({ ...view, state }, cache);
    expect(info.printingId).toBe('test-bear-printing-id');
    expect(copiedArtSource({ ...view, state })).toEqual(bearArt);
  });

  it('prefers the copied art over the art of the source card and of the token itself', () => {
    const token = tokenDef({ copyArt: bearArt });
    const tokenArt = { [tokenArtKey(token)]: 'the-token-own-printing' };
    expect(getGroupCardInfo(tokenGroup(token), cache, tokenArt).printingId).toBe(
      'test-bear-printing-id',
    );
  });

  it('shows no art, not the art of the token itself, while the copied card is loading', () => {
    const token = tokenDef({
      copyArt: { kind: 'card', value: { oracleId: 'unloaded', face: 0 } },
    });
    const tokenArt = { [tokenArtKey(token)]: 'the-token-own-printing' };
    expect(getGroupCardInfo(tokenGroup(token), cache, tokenArt).printingId).toBeNull();
  });

  it('shows the art of a copied token that has art of its own', () => {
    const goblin = tokenDef({ name: 'Test Goblin', source: null });
    const copy = tokenDef({ name: 'Test Goblin', copyArt: { kind: 'token', value: goblin } });
    const tokenArt = {
      [tokenArtKey(goblin)]: 'goblin-printing',
      [tokenArtKey(copy)]: 'wrong-printing',
    };
    expect(getGroupCardInfo(tokenGroup(copy), cache, tokenArt).printingId).toBe('goblin-printing');
  });

  it('notes what a token changes about the card it copies', () => {
    const cat = {
      ...cache,
      bear: makeCardDetail('Test Bear', {
        typeLine: 'Creature - Cat',
        colors: ['G'],
        power: '2',
        toughness: '2',
      }),
    };
    const copy = {
      cardTypes: ['creature' as const],
      subtypes: ['Cat'],
      colors: ['green' as const],
      power: 2,
      toughness: 2,
      copyArt: bearArt,
    };
    const notes = (token: TokenDef) =>
      activeEffects(tokenGroup(token), getGroupCardInfo(tokenGroup(token), cat));
    expect(notes(tokenDef(copy))).toEqual([]);
    expect(
      notes(
        tokenDef({
          ...copy,
          subtypes: ['Cat', 'Zombie'],
          colors: ['black'],
          power: 4,
          toughness: 4,
        }),
      ),
    ).toEqual(['Is now black', 'Is now: Creature - Cat Zombie', 'Is now 4/4']);
  });

  it('keeps the copied art for a pile of identical copies', () => {
    const token = tokenDef({ copyArt: bearArt });
    const info = getGroupCardInfo(tokenGroup(token, '5'), cache);
    expect(info.printingId).toBe('test-bear-printing-id');
  });

  it('shows the copied art of a token in a full group, too', () => {
    const group: Group = {
      id: 4,
      qty: '1',
      pinned: false,
      state: makeObjectState({ kind: { kind: 'token', value: tokenDef({ copyArt: bearArt }) } }),
    };
    expect(getGroupCardInfo(group, cache).printingId).toBe('test-bear-printing-id');
  });
});

describe('an ability on the stack', () => {
  function abilityView(artSource?: GroupArt, currentName?: string) {
    const view = makeGroupView(4, {
      state: makeObjectViewState({
        kind: {
          kind: 'ability',
          value: {
            sourceGroupId: 1,
            sourceCardId: 'clone',
            sourceSnapshot: null,
            abilityIndex: 0,
            ability: null,
            kind: 'activated',
            controller: 0,
            targets: [],
            chosenModes: [],
            xValue: null,
            effects: [],
            triggerContext: null,
          },
        },
        ...(artSource ? { artSource } : {}),
      }),
    });
    if (currentName) view.state.currentName = currentName;
    return view;
  }

  it('is named after its source card', () => {
    const info = getGroupCardInfo(abilityView(), cache);
    expect(info.name).toBe('Test Clone ability');
    expect(info.printingId).toBe('test-clone-printing-id');
  });

  it('shows the name and art of what its source copies', () => {
    const view = abilityView({ kind: 'card', value: { oracleId: 'bear', face: 0 } }, 'Test Bear');
    const info = getGroupCardInfo(view, cache);
    expect(info.name).toBe('Test Bear ability');
    expect(info.printingId).toBe('test-bear-printing-id');
  });
});

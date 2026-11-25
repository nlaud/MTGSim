import { describe, expect, it } from 'vitest';
import type { CardDetail } from '../../generated/CardDetail';
import type { TokenDef } from '../../generated/TokenDef';
import { getGroupCardInfo, tokenArtKey } from './types';
import { makeCardDetail, makeGroupView, makeObjectViewState } from './testGroups';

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

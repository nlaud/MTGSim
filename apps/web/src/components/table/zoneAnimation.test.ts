import { describe, expect, it } from 'vitest';
import type { FullView } from '../../generated/FullView';
import type { Group } from '../../generated/Group';
import { findZoneMoves, kindKey } from './zoneAnimation';
import { makeObjectState, permanent } from './testGroups';

function obj(id: number, name: string, qty = '1', token = false): Group {
  if (token) {
    return {
      id,
      qty,
      pinned: false,
      state: makeObjectState({
        kind: {
          kind: 'token',
          value: {
            name,
            cardTypes: ['creature'],
            supertypes: [],
            subtypes: [],
            colors: [],
            power: 1,
            toughness: 1,
            keywords: [],
            abilities: [],
            manaCost: null,
            source: null,
          },
        },
      }),
    };
  }
  return permanent(id, name, {}, qty);
}

interface Zones {
  battlefield?: Group[];
  phasedOut?: Group[];
  stack?: Group[];
  hand?: Group[];
  library?: Group[];
  graveyard?: Group[];
}

const view = (z: Zones) =>
  ({
    battlefield: z.battlefield ?? [],
    phasedOut: z.phasedOut ?? [],
    stack: z.stack ?? [],
    exile: [],
    command: [],
    players: [
      { seat: 0, hand: z.hand ?? [], library: z.library ?? [], graveyard: z.graveyard ?? [] },
    ],
  }) as unknown as FullView;

describe('findZoneMoves', () => {
  it('does not move a permanent that phases out', () => {
    const before = view({ battlefield: [obj(1, 'bear')] });
    const after = view({ phasedOut: [obj(1, 'bear')] });
    expect(findZoneMoves(before, after)).toEqual([]);
  });

  it('flies a creature spell from the stack to the battlefield when it resolves', () => {
    const before = view({ stack: [obj(5, 'bear')] });
    const after = view({ battlefield: [obj(9, 'bear')] });
    expect(findZoneMoves(before, after)).toEqual([
      {
        kind: 'card:bear',
        from: { zone: 'stack', seat: 0 },
        to: { zone: 'battlefield', seat: 0 },
        count: 1,
      },
    ]);
  });

  it('flies a cast spell from the hand to the stack, and a resolved one to the graveyard', () => {
    const inHand = view({ hand: [obj(1, 'bolt')] });
    const onStack = view({ stack: [obj(2, 'bolt')] });
    const resolved = view({ graveyard: [obj(3, 'bolt')] });
    expect(findZoneMoves(inHand, onStack)[0]).toMatchObject({
      from: { zone: 'hand' },
      to: { zone: 'stack' },
    });
    expect(findZoneMoves(onStack, resolved)[0]).toMatchObject({
      from: { zone: 'stack' },
      to: { zone: 'graveyard' },
    });
  });

  it('leaves draws to their own flight', () => {
    const before = view({ library: [obj(1, 'forest', '3')] });
    const after = view({ library: [obj(1, 'forest', '2')], hand: [obj(2, 'forest')] });
    expect(findZoneMoves(before, after)).toEqual([]);
  });

  it('keeps a spell that draws a card of its own kind apart from the card it draws', () => {
    const before = view({ stack: [obj(5, 'insight')], library: [obj(1, 'insight', '3')] });
    const after = view({
      graveyard: [obj(6, 'insight')],
      library: [obj(1, 'insight', '2')],
      hand: [obj(7, 'insight')],
    });
    expect(findZoneMoves(before, after)).toEqual([
      {
        kind: 'card:insight',
        from: { zone: 'stack', seat: 0 },
        to: { zone: 'graveyard', seat: 0 },
        count: 1,
      },
    ]);
  });

  it('grows new tokens in, and sends dying tokens to the graveyard on their way out', () => {
    const none = view({});
    const tokens = view({ battlefield: [obj(4, 'Elf', '20', true)] });
    expect(findZoneMoves(none, tokens)).toEqual([
      { kind: 'token:Elf', from: null, to: { zone: 'battlefield', seat: 0 }, count: 3 },
    ]);
    expect(findZoneMoves(tokens, none)).toEqual([
      {
        kind: 'token:Elf',
        from: { zone: 'battlefield', seat: 0 },
        to: { zone: 'graveyard', seat: 0 },
        count: 3,
      },
    ]);
  });

  it('shows nothing when a pile only splits or taps on the battlefield', () => {
    const before = view({ battlefield: [obj(1, 'forest', '3')] });
    const after = view({ battlefield: [obj(1, 'forest', '2'), obj(2, 'forest', '1')] });
    expect(findZoneMoves(before, after)).toEqual([]);
  });

  it('names cards by their card and tokens by their name', () => {
    expect(kindKey(obj(1, 'bear').state.kind)).toBe('card:bear');
    expect(kindKey(obj(1, 'Elf', '1', true).state.kind)).toBe('token:Elf');
    expect(
      kindKey({
        kind: 'ability',
        value: {
          sourceGroupId: 1,
          sourceCardId: 'sage',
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
      }),
    ).toBe('ability:1:0');
    expect(kindKey(null)).toBeUndefined();
  });
});

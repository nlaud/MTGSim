import { describe, expect, it } from 'vitest';
import type { TargetSpec } from '../../generated/TargetSpec';
import { describeFilter, describeTargetFilter, targetPromptText } from './targetPrompt';

describe('describeFilter', () => {
  it('names the type and who controls it', () => {
    expect(
      describeFilter({ and: [{ hasType: 'creature' }, { controlledByPlayer: 1 }] }, [
        'Seat 1',
        'Seat 2',
      ]),
    ).toBe('creature controlled by Seat 2');
    expect(describeFilter({ and: [{ controller: 'you' }, { hasType: 'creature' }] })).toBe(
      'creature you control',
    );
  });

  it('names the player instead of saying an opponent as well', () => {
    expect(
      describeFilter({
        and: [
          { and: [{ hasType: 'creature' }, { controller: 'opponent' }] },
          { controlledByPlayer: 2 },
        ],
      }),
    ).toBe('creature controlled by Seat 3');
  });

  it('puts adjectives first and falls back to permanent', () => {
    expect(describeFilter({ and: [{ color: 'red' }, 'tapped', { hasType: 'artifact' }] })).toBe(
      'red tapped artifact',
    );
    expect(describeFilter({ controller: 'opponent' })).toBe('permanent an opponent controls');
  });
});

describe('describeTargetFilter', () => {
  it('says what each kind of target can be', () => {
    expect(describeTargetFilter('anyTarget')).toBe('any target');
    expect(describeTargetFilter('player')).toBe('a player');
    expect(describeTargetFilter({ permanent: { hasType: 'enchantment' } })).toBe('an enchantment');
    expect(describeTargetFilter({ spell: { hasType: 'creature' } })).toBe('a creature spell');
  });
});

describe('targetPromptText', () => {
  const specs: TargetSpec[] = [
    {
      filter: { permanent: { and: [{ hasType: 'creature' }, { controlledByPlayer: 1 }] } },
      count: 1,
    },
    {
      filter: { permanent: { and: [{ hasType: 'creature' }, { controlledByPlayer: 2 }] } },
      count: 1,
    },
  ];

  it('asks for one target per opponent, bound to that opponent', () => {
    expect(targetPromptText(specs, 0, ['Seat 1', 'Seat 2', 'Seat 3'])).toBe(
      'Choose target (1/2): a creature controlled by Seat 2',
    );
    expect(targetPromptText(specs, 1, ['Seat 1', 'Seat 2', 'Seat 3'])).toBe(
      'Choose target (2/2): a creature controlled by Seat 3',
    );
  });

  it('leaves out the count for a single target', () => {
    expect(targetPromptText([{ filter: 'anyTarget', count: 1 }], 0)).toBe(
      'Choose target: any target',
    );
  });
});

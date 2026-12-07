import { describe, expect, it } from 'vitest';
import type { TargetSpec } from '../../generated/TargetSpec';
import type { TargetChoice } from '../../generated/TargetChoice';
import {
  describeFilter,
  describeTargetFilter,
  keepSingleChoices,
  slotChoices,
  targetPromptText,
  targetSlotGroups,
} from './targetPrompt';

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
      chooser: 'controller',
    },
    {
      filter: { permanent: { and: [{ hasType: 'creature' }, { controlledByPlayer: 2 }] } },
      count: 1,
      chooser: 'controller',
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
    expect(targetPromptText([{ filter: 'anyTarget', count: 1, chooser: 'controller' }], 0)).toBe(
      'Choose target: any target',
    );
  });
});

describe('targetPromptText for an opponent who picks', () => {
  it('says whose spell or ability the target is for', () => {
    const specs: TargetSpec[] = [
      {
        filter: { permanent: { hasType: 'creature' } },
        count: 1,
        chooser: 'opponent',
      },
    ];
    expect(targetPromptText(specs, 0, [], false, 'Seat 1')).toBe(
      'Choose target for Seat 1: a creature',
    );
  });
});

describe('targetPromptText for a copy', () => {
  it('says the targets are new ones for the copy and that the current one may stay', () => {
    const specs: TargetSpec[] = [
      { filter: 'anyTarget', count: 1, chooser: 'controller' },
      { filter: 'player', count: 1, chooser: 'controller' },
    ];
    expect(targetPromptText(specs, 1, [], true)).toBe(
      'Choose a new target for the copy (2/2): a player. Choose the current target to keep it',
    );
  });
});

describe('target slot groups', () => {
  const creature: TargetSpec = {
    filter: { permanent: { hasType: 'creature' } },
    count: 2,
    chooser: 'controller',
  };
  const player: TargetSpec = { filter: 'player', count: 1, chooser: 'controller' };
  const bear: TargetChoice = { kind: 'object', value: 4 };
  const ogre: TargetChoice = { kind: 'object', value: 5 };

  it('puts the slots of "two target creatures" in one group and others in their own', () => {
    expect(targetSlotGroups([creature, creature, player, creature, creature])).toEqual([
      0, 0, 1, 2, 2,
    ]);
  });

  it('does not offer the creature already chosen for another slot of the same group', () => {
    const specs = [creature, creature];
    const legal = [
      [bear, ogre],
      [bear, ogre],
    ];
    expect(slotChoices(specs, legal, [], 0)).toEqual([bear, ogre]);
    expect(slotChoices(specs, legal, [bear], 1)).toEqual([ogre]);
  });

  it('offers a pile again while it holds an object no slot of the group has taken', () => {
    const three: TargetSpec = { ...creature, count: 3, chooser: 'controller' };
    const specs = [three, three, three];
    const legal = [
      [bear, ogre],
      [bear, ogre],
      [bear, ogre],
    ];
    // Bear is a pile of two equal creatures, Ogre a single one.
    const pileSize = (id: number) => (id === 4 ? 2 : 1);
    expect(slotChoices(specs, legal, [bear], 1, pileSize)).toEqual([bear, ogre]);
    expect(slotChoices(specs, legal, [bear, bear], 2, pileSize)).toEqual([ogre]);
    expect(slotChoices(specs, legal, [ogre], 1, pileSize)).toEqual([bear]);
  });

  it('offers the same creature again to a different use of the word target', () => {
    const specs: TargetSpec[] = [
      { filter: { permanent: { hasType: 'creature' } }, count: 1, chooser: 'controller' },
      { filter: { permanent: { hasType: 'creature' } }, count: 1, chooser: 'controller' },
    ];
    const legal = [
      [bear, ogre],
      [bear, ogre],
    ];
    expect(slotChoices(specs, legal, [bear], 1)).toEqual([bear, ogre]);
  });
});

describe('keepSingleChoices', () => {
  const spec: TargetSpec = {
    filter: { cardInYourGraveyard: { hasType: 'enchantment' } },
    count: 1,
    chooser: 'controller',
  };
  const old: TargetChoice = { kind: 'object', value: 4 };
  const fresh: TargetChoice = { kind: 'object', value: 8 };

  it('keeps the current target of every slot that has no other choice for a copy', () => {
    const legal = [[old], [old, fresh]];
    expect(keepSingleChoices([spec, spec], legal, [old, old], [])).toEqual([old]);
    expect(keepSingleChoices([spec, spec], [[old, fresh], [old]], [old, old], [fresh])).toEqual([
      fresh,
      old,
    ]);
  });

  it('asks every slot of a question that is not about a copy', () => {
    expect(keepSingleChoices([spec], [[old]], [], [])).toEqual([]);
  });
});

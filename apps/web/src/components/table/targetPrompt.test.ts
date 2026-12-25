import { describe, expect, it } from 'vitest';
import type { Filter } from '../../generated/Filter';
import type { TargetFilter } from '../../generated/TargetFilter';
import type { TargetSpec } from '../../generated/TargetSpec';
import type { TargetChoice } from '../../generated/TargetChoice';
import {
  describeFilter,
  describeTargetFilter,
  keepSingleChoices,
  allMandatoryChosen,
  chooseForSlot,
  endOfGroup,
  openSlots,
  slotChoices,
  targetPromptText,
  targetRequestText,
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
    expect(describeFilter({ and: [{ hasType: 'creature' }, { not: { controller: 'you' } }] })).toBe(
      "creature you don't control",
    );
  });

  it('says another, and one of several kinds', () => {
    expect(
      describeTargetFilter({
        permanent: { and: [{ hasType: 'creature' }, { not: 'selfRef' }, { controller: 'you' }] },
      }),
    ).toBe('another creature you control');
    expect(
      describeFilter({ or: [{ hasType: 'artifact' }, { hasType: 'enchantment' }, 'token'] }),
    ).toBe('artifact, enchantment, or token');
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

  it('says that player for a player the ability names', () => {
    expect(
      describeFilter({
        and: [{ hasType: 'artifact' }, { controlledBy: 'triggeringPlayer' }],
      }),
    ).toBe('artifact that player controls');
  });

  it('puts adjectives first and falls back to permanent', () => {
    expect(describeFilter({ and: [{ color: 'red' }, 'tapped', { hasType: 'artifact' }] })).toBe(
      'red tapped artifact',
    );
    expect(describeFilter({ controller: 'opponent' })).toBe('permanent an opponent controls');
  });

  it('has its own words for each filter without a value', () => {
    expect(describeFilter({ and: ['token', { hasType: 'creature' }] })).toBe('creature token');
    expect(describeFilter({ and: ['faceDown', { hasType: 'creature' }] })).toBe(
      'face-down creature',
    );
    expect(describeFilter('commander')).toBe('commander');
    expect(describeFilter({ and: [{ hasType: 'creature' }, 'hasAdventure'] })).toBe(
      'creature with an Adventure',
    );
    expect(describeFilter('activatedThisTurn')).toBe(
      'permanent whose activated ability was activated this turn',
    );
  });

  it('says what a spell targets', () => {
    expect(describeFilter({ and: [{ hasType: 'instant' }, { targetCount: 1 }] })).toBe(
      'instant with one target',
    );
    expect(describeFilter({ and: [{ hasType: 'instant' }, { targets: 'attacking' }] })).toBe(
      'instant that targets an attacking permanent',
    );
  });
});

describe('describeTargetFilter', () => {
  it('says what each kind of target can be', () => {
    expect(describeTargetFilter('anyTarget')).toBe('any target');
    expect(describeTargetFilter('player')).toBe('a player');
    expect(describeTargetFilter({ permanent: { hasType: 'enchantment' } })).toBe('an enchantment');
    expect(describeTargetFilter({ spell: { hasType: 'creature' } })).toBe('a creature spell');
    expect(describeTargetFilter({ spell: { and: [] } })).toBe('a spell');
  });

  it('names the card before what limits it', () => {
    const spirit = {
      and: [
        { hasSubtype: 'Spirit' },
        { propertyCompare: { prop: 'manaValue', cmp: 'lessOrEqual', value: { fixed: '3' } } },
      ],
    } satisfies Filter;
    expect(describeTargetFilter({ cardInYourGraveyard: spirit })).toBe(
      'a Spirit card with mana value 3 or less in your graveyard',
    );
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
    expect(targetPromptText(specs, [0], ['Seat 1', 'Seat 2', 'Seat 3'])).toBe(
      'Choose target (1/2): a creature controlled by Seat 2',
    );
    expect(targetPromptText(specs, [1], ['Seat 1', 'Seat 2', 'Seat 3'])).toBe(
      'Choose target (2/2): a creature controlled by Seat 3',
    );
  });

  it('leaves out the count for a single target', () => {
    expect(targetPromptText([{ filter: 'anyTarget', count: 1, chooser: 'controller' }], [0])).toBe(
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
    expect(targetPromptText(specs, [0], [], { askedFor: 'Seat 1' })).toBe(
      'Choose target for Seat 1: a creature',
    );
  });
});

describe('targetRequestText for new targets', () => {
  it('names the spell that gets new targets and says when the current one may stay', () => {
    const specs: TargetSpec[] = [
      { filter: 'anyTarget', count: 1, chooser: 'controller' },
      { filter: 'player', count: 1, chooser: 'controller' },
    ];
    const request = {
      kind: 'chooseTargets' as const,
      seat: 0,
      spellGroupId: 3,
      targets: specs,
      legalChoices: [[], [{ kind: 'player' as const, value: 1 }]],
      current: [
        { kind: 'player' as const, value: 0 },
        { kind: 'player' as const, value: 1 },
      ],
      cancellable: false,
      sourceName: 'Synthetic Bolt',
      text: '',
      askedFor: null,
    };
    expect(targetRequestText(request, [1], [{ kind: 'player', value: 0 }], [])).toBe(
      'Choose a new target for Synthetic Bolt (2/2): a player. Choose the current target to keep it',
    );
    const mustChange = { ...request, legalChoices: [[], [{ kind: 'player' as const, value: 0 }]] };
    expect(targetRequestText(mustChange, [1], [{ kind: 'player', value: 1 }], [])).toBe(
      'Choose a new target for Synthetic Bolt (2/2): a player',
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

describe('another target', () => {
  const creature: TargetFilter = { permanent: { hasType: 'creature' } };
  const specs: TargetSpec[] = [
    { filter: creature, count: 1, chooser: 'controller' },
    { filter: creature, count: 1, chooser: 'controller', differsFrom: 1 },
  ];
  const first: TargetChoice = { kind: 'object', value: 4 };
  const second: TargetChoice = { kind: 'object', value: 5 };

  it('is not offered for a target that is chosen already', () => {
    const legal = [
      [first, second],
      [first, second],
    ];
    expect(slotChoices(specs, legal, [first], 1)).toEqual([second]);
    expect(slotChoices(specs, legal, [first], 1, () => 2)).toEqual([first, second]);
  });

  it('is named as another one in the prompt', () => {
    expect(targetPromptText(specs, [0])).toBe('Choose target (1/2): a creature');
    expect(targetPromptText(specs, [1])).toBe('Choose target (2/2): another creature');
  });
});

describe('targets that may be left out', () => {
  const artifactOf = (seat: number): TargetSpec => ({
    filter: { permanent: { and: [{ hasType: 'artifact' }, { controlledByPlayer: seat }] } },
    count: 1,
    chooser: 'controller',
    upTo: true,
  });
  const first: TargetChoice = { kind: 'object', value: 4 };
  const second: TargetChoice = { kind: 'object', value: 5 };
  const skipped: TargetChoice = { kind: 'skipped' };
  const names = ['Seat 1', 'Seat 2', 'Seat 3'];
  const request = {
    kind: 'chooseTargets' as const,
    seat: 0,
    spellGroupId: 3,
    targets: [artifactOf(1), artifactOf(2)],
    legalChoices: [[first], [second]],
    current: [],
    cancellable: true,
    sourceName: 'Synthetic Wave',
    text: '',
    askedFor: null,
  };

  it('asks for the target of every opponent at once', () => {
    expect(openSlots(request, [])).toEqual([0, 1]);
    expect(targetRequestText(request, [0, 1], [], names)).toBe(
      'Choose target (1/2): an artifact controlled by Seat 2 or an artifact controlled by Seat 3',
    );
  });

  it('still asks for the first opponent after the second one was chosen', () => {
    const chosen = chooseForSlot([], 1, second);
    expect(chosen).toEqual([skipped, second]);
    expect(openSlots(request, chosen)).toEqual([0]);
    expect(targetRequestText(request, [0], chosen, names)).toBe(
      'Choose target (2/2): an artifact controlled by Seat 2',
    );
    expect(openSlots(request, chooseForSlot(chosen, 0, first))).toEqual([]);
  });

  it('does not ask for an opponent without a legal target', () => {
    const one = { ...request, legalChoices: [[], [second]] };
    expect(openSlots(one, [])).toEqual([1]);
    expect(targetRequestText(one, [1], [], names)).toBe(
      'Choose target: an artifact controlled by Seat 3',
    );
  });

  it('asks up to the next target that must be chosen, and past a group that was closed', () => {
    const creature: TargetSpec = {
      filter: { permanent: { hasType: 'creature' } },
      count: 1,
      chooser: 'controller',
    };
    const targets = [artifactOf(1), creature, artifactOf(2)];
    const mixed = { ...request, targets, legalChoices: [[first], [first, second], [second]] };
    expect(openSlots(mixed, [])).toEqual([0, 1]);
    expect(allMandatoryChosen(targets, [first])).toBe(false);
    expect(openSlots(mixed, [], endOfGroup(targets, 0))).toEqual([1]);
    const chosen = chooseForSlot([], 1, first);
    expect(allMandatoryChosen(targets, chosen)).toBe(true);
    expect(openSlots(mixed, chosen, 1)).toEqual([2]);
  });

  it('does not offer the target of a later "another target" to the slot before it', () => {
    const creature: TargetSpec = {
      filter: { permanent: { hasType: 'creature' } },
      count: 1,
      chooser: 'controller',
      upTo: true,
    };
    const targets = [creature, { ...creature, differsFrom: 1 }];
    const legal = [
      [first, second],
      [first, second],
    ];
    expect(slotChoices(targets, legal, [skipped, first], 0)).toEqual([second]);
  });

  it('asks for new targets one after the other', () => {
    const copy = { ...request, current: [first, second] };
    expect(openSlots(copy, [])).toEqual([0]);
    expect(openSlots(copy, [first])).toEqual([1]);
    expect(openSlots(copy, [first, second])).toEqual([]);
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

  it('names the power that mentor compares with', () => {
    expect(
      describeFilter(
        {
          propertyCompare: {
            prop: 'power',
            cmp: 'less',
            value: { property: { of: 'source', prop: 'power' } },
          },
        },
        [],
      ),
    ).toContain("with power less than this permanent's power");
  });
});

import { describe, expect, it } from 'vitest';
import type { Ability } from '../../generated/Ability';
import type { ManaCost } from '../../generated/ManaCost';
import type { ObjectViewState } from '../../generated/ObjectViewState';
import type { PriorityAction } from '../../generated/PriorityAction';
import type { SpecialActionKind } from '../../generated/SpecialActionKind';
import {
  directAction,
  permanentActions,
  splitAbilityText,
  type CardActionContext,
} from './cardActions';
import { makeGroupView, makeObjectViewState } from './testGroups';

const mana = (generic: number): ManaCost => ({
  generic,
  white: 0,
  blue: 0,
  black: 0,
  red: 0,
  green: 0,
  colorless: 0,
  hybrid: [],
  phyrexian: [],
  snow: 0,
  x: 0,
});

const tapToDraw = {
  activated: {
    costs: ['tap'],
    effects: [{ draw: { count: { fixed: '1' }, player: 'you' } }],
    is_mana_ability: false,
    restrictions: [],
  },
} as unknown as Ability;

const levelBar = (level: number) =>
  ({
    activated: {
      costs: [{ mana: mana(level) }],
      effects: [{ setClassLevel: { level } }],
      is_mana_ability: false,
      restrictions: ['sorcerySpeed'],
    },
  }) as unknown as Ability;

const permanent = (state: Partial<ObjectViewState>, qty = '1') =>
  makeGroupView(7, { qty, state: makeObjectViewState(state) });

const activate = (abilityIndex: number): PriorityAction => ({
  kind: 'activateAbility',
  groupId: 7,
  abilityIndex,
  qty: '1',
  isManaAbility: false,
});

const special = (action: SpecialActionKind): PriorityAction => ({
  kind: 'special',
  groupId: 7,
  action,
});

const context = (overrides: Partial<CardActionContext> = {}): CardActionContext => ({
  cardName: 'Test Card',
  legalActions: [],
  isPriority: true,
  prioritySeat: 0,
  ...overrides,
});

describe('splitAbilityText', () => {
  it('splits the cost from the effect and leaves reminder text out', () => {
    expect(splitAbilityText('{2}, {T}: Draw a card. (Then rest.)')).toEqual({
      cost: '{2}, {T}',
      effect: 'Draw a card.',
    });
    expect(splitAbilityText('Equip {2} ({2}: Attach it.)')).toEqual({
      cost: null,
      effect: 'Equip {2}',
    });
  });
});

describe('permanentActions', () => {
  it('turns a face-down permanent face up with one click', () => {
    const group = permanent({ faceDown: true, turnUpCosts: [[{ mana: mana(3) }]] });
    const actions = permanentActions(
      group,
      context({ legalActions: [special({ kind: 'turnFaceUp', cost: 0 })] }),
    );
    expect(actions.map((a) => [a.costText, a.effectText])).toEqual([['{3}', 'Turn it face up.']]);
    expect(directAction(group, actions, false)?.run).toEqual({
      kind: 'special',
      action: { kind: 'turnFaceUp', cost: 0 },
    });
  });

  it('offers each cost that turns a face-down permanent face up', () => {
    const group = permanent({
      faceDown: true,
      turnUpCosts: [[{ mana: mana(3) }], [{ mana: mana(1) }]],
    });
    const legalActions = [special({ kind: 'turnFaceUp', cost: 1 })];
    const actions = permanentActions(group, context({ legalActions }));
    expect(actions.map((a) => [a.costText, a.isLegal])).toEqual([
      ['{3}', false],
      ['{1}', true],
    ]);
  });

  it('asks when a face-down permanent also has an ability', () => {
    const group = permanent({
      faceDown: true,
      turnUpCosts: [[{ mana: mana(3) }]],
      abilities: [tapToDraw],
    });
    const legalActions = [special({ kind: 'turnFaceUp', cost: 0 }), activate(0)];
    const actions = permanentActions(group, context({ legalActions }));
    expect(actions).toHaveLength(2);
    expect(directAction(group, actions, false)).toBeNull();
  });

  it('leaves the doors of a Room to the halves of its card on the tile', () => {
    const doors = [
      { name: 'Test Hall', unlocked: true, cost: mana(1) },
      { name: 'Test Cellar', unlocked: false, cost: mana(2) },
    ];
    const group = permanent({ doors });
    const unlock = special({ kind: 'unlockDoor', door: 1 });
    expect(permanentActions(group, context({ legalActions: [unlock] }))).toEqual([]);
  });

  it('offers only the next level of a Class, next to its other abilities', () => {
    const group = permanent({ classLevel: 1, abilities: [levelBar(2), levelBar(3), tapToDraw] });
    const actions = permanentActions(group, context({ legalActions: [activate(0)] }));
    expect(actions.map((a) => a.run)).toEqual([
      { kind: 'ability', abilityIndex: 0 },
      { kind: 'ability', abilityIndex: 2 },
    ]);
    expect(actions[0]).toMatchObject({ kindLabel: 'Level up', effectText: 'Becomes level 2.' });
  });

  it('says the rules text of an ability when the view has it', () => {
    const group = permanent({ abilities: [tapToDraw] });
    const abilityTexts = [{ groupId: 7, abilityIndex: 0, text: '{T}: Draw a card, then discard.' }];
    const [action] = permanentActions(group, context({ abilityTexts }));
    expect(action).toMatchObject({ costText: '{T}', effectText: 'Draw a card, then discard.' });
  });

  it('offers to pay to ignore a static ability, also of another player', () => {
    const ability = {
      specialAction: {
        ignorePreviousStatic: { cost: [{ mana: mana(1) }], any_player: true },
      },
    } as unknown as Ability;
    const group = permanent({ controller: 1, abilities: [tapToDraw, ability] });
    const ignore = special({ kind: 'useAbility', abilityIndex: 1 });
    const actions = permanentActions(group, context({ legalActions: [ignore] }));
    expect(actions).toHaveLength(1);
    expect(actions[0]).toMatchObject({ costText: '{1}', isLegal: true });
    expect(actions[0]?.effectText).toContain('ignore the static ability');
  });

  it('lists nothing for a permanent of another player that the seat cannot use', () => {
    const group = permanent({ controller: 1, abilities: [tapToDraw] });
    expect(permanentActions(group, context())).toEqual([]);
  });

  it('offers to end the effect that made the permanent an Aura', () => {
    const group = permanent({ endAuraEffectCost: mana(1) });
    const actions = permanentActions(
      group,
      context({ legalActions: [special({ kind: 'endEffect' })] }),
    );
    expect(actions[0]).toMatchObject({ costText: '{1}', isLegal: true });
  });

  it('says why an ability cannot be used', () => {
    const reason = (state: Partial<ObjectViewState>, isPriority = true) =>
      permanentActions(permanent({ abilities: [tapToDraw], ...state }), context({ isPriority }))[0]
        ?.disabledReason;
    expect(reason({ tapped: true })).toBe('Already tapped');
    expect(reason({ summoningSick: true })).toBe('Summoning sick');
    expect(reason({})).toBe('Cannot pay cost');
    expect(reason({}, false)).toBe('Not your priority');
  });
});

describe('directAction', () => {
  it('asks for a pile at priority', () => {
    const group = permanent({ abilities: [tapToDraw] }, '3');
    const actions = permanentActions(group, context({ legalActions: [activate(0)] }));
    expect(directAction(group, actions, false)).toBeNull();
  });

  it('uses one of a pile while a cost is paid', () => {
    const group = permanent({ abilities: [tapToDraw] }, '3');
    const actions = permanentActions(group, context({ legalActions: [activate(0)] }));
    expect(directAction(group, actions, true)?.run).toEqual({ kind: 'ability', abilityIndex: 0 });
  });

  it('counts only the abilities that can help while a cost is paid', () => {
    const group = permanent({ abilities: [tapToDraw, tapToDraw] });
    const actions = permanentActions(group, context({ legalActions: [activate(1)] }));
    expect(directAction(group, actions, false)).toBeNull();
    expect(directAction(group, actions, true)?.run).toEqual({ kind: 'ability', abilityIndex: 1 });
  });

  it('does nothing at once when the only action cannot be taken', () => {
    const group = permanent({ abilities: [tapToDraw] });
    expect(directAction(group, permanentActions(group, context()), false)).toBeNull();
  });
});

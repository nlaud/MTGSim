import { act, renderHook } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { Step } from '../../generated/Step';
import {
  activatableAbilityIds,
  unlockableDoors,
  manaAbilityActions,
  playableLandIds,
  priorityHasActions,
  shouldAutoPass,
  useFullControl,
} from './priority';
import type { PriorityContext } from './priority';

const priority = (landIds: number[]): DecisionRequest => ({
  kind: 'priority',
  seat: 0,
  actions: landIds.map((groupId) => ({ kind: 'playLand' as const, groupId })),
  blocked: [],
});

const activate = (groupId: number, isManaAbility: boolean) => ({
  kind: 'activateAbility' as const,
  groupId,
  abilityIndex: 0,
  qty: '1',
  isManaAbility,
});

const priorityWith = (actions: Extract<DecisionRequest, { kind: 'priority' }>['actions']) =>
  ({ kind: 'priority', seat: 0, actions, blocked: [] }) satisfies DecisionRequest;

const mulligan: DecisionRequest = { kind: 'mulligan', seat: 1, mulliganCount: 0 };

describe('priorityHasActions', () => {
  it('follows the action list from the engine', () => {
    expect(priorityHasActions(priority([7]))).toBe(true);
    expect(priorityHasActions(priority([]))).toBe(false);
    expect(priorityHasActions(mulligan)).toBe(false);
  });

  it('holds priority for a loyalty or other non-mana activated ability', () => {
    expect(priorityHasActions(priorityWith([activate(3, false)]))).toBe(true);
    expect(priorityHasActions(priorityWith([activate(3, true), activate(4, false)]))).toBe(true);
  });

  it('lets a player with only mana abilities pass', () => {
    expect(priorityHasActions(priorityWith([activate(3, true), activate(4, true)]))).toBe(false);
  });
});

describe('manaAbilityActions', () => {
  it('lists only mana abilities, one per source', () => {
    const request = priorityWith([activate(3, true), activate(4, false), activate(3, true)]);
    expect(manaAbilityActions(request).map((a) => a.groupId)).toEqual([3]);
  });
});

describe('manaAbilityActions while a die roll is modified', () => {
  it('lists the mana abilities the roll request offers', () => {
    const request: DecisionRequest = {
      kind: 'modifyDieRoll',
      seat: 0,
      rolls: [[6, 2]],
      options: [],
      manaAbilities: [activate(8, true)],
      sourceName: '',
      text: '',
    };
    expect(manaAbilityActions(request).map((a) => a.groupId)).toEqual([8]);
  });
});

describe('activatableAbilityIds', () => {
  it('lists permanents with a non-mana ability, once each', () => {
    const request = priorityWith([
      activate(3, true),
      activate(4, false),
      activate(4, false),
      activate(5, false),
    ]);
    expect(activatableAbilityIds(request)).toEqual([4, 5]);
  });

  it('lists permanents with a special action of the ability menu, but not a door to unlock', () => {
    const request = priorityWith([
      { kind: 'special', groupId: 6, action: { kind: 'useAbility', abilityIndex: 1 } },
      { kind: 'special', groupId: 7, action: { kind: 'endEffect' } },
      { kind: 'special', groupId: 8, action: { kind: 'unlockDoor', door: 0 } },
    ]);
    expect(activatableAbilityIds(request)).toEqual([6, 7]);
    expect(unlockableDoors(request)).toEqual([{ groupId: 8, door: 0 }]);
    expect(unlockableDoors(mulligan)).toEqual([]);
  });

  it('leaves out a permanent that has only mana abilities', () => {
    expect(activatableAbilityIds(priorityWith([activate(3, true)]))).toEqual([]);
  });

  it('is empty when the request is not a priority request', () => {
    expect(activatableAbilityIds(mulligan)).toEqual([]);
    expect(activatableAbilityIds(null)).toEqual([]);
  });
});

describe('playableLandIds', () => {
  it('lists the land plays from a priority request', () => {
    expect(playableLandIds(priority([7, 9]))).toEqual([7, 9]);
    expect(playableLandIds(mulligan)).toEqual([]);
    expect(playableLandIds(null)).toEqual([]);
  });
});

describe('shouldAutoPass', () => {
  const at = (
    step: Step,
    activePlayer = 0,
    stack: { state: { controller: number } }[] = [],
    stackJustResolved = false,
  ): PriorityContext => ({ step, activePlayer, stack, stackJustResolved });
  const spellBy = (controller: number) => ({ state: { controller } });

  it('passes a priority with nothing to do unless that seat has full control', () => {
    expect(shouldAutoPass(priority([]), {}, at('preCombatMain'))).toBe(true);
    expect(shouldAutoPass(priority([]), { 0: true }, at('upkeep'))).toBe(false);
    expect(shouldAutoPass(priority([]), { 1: true }, at('upkeep'))).toBe(true);
  });

  it('holds in the main phase for a loyalty ability and passes for mana abilities only', () => {
    expect(shouldAutoPass(priorityWith([activate(3, false)]), {}, at('preCombatMain'))).toBe(false);
    expect(shouldAutoPass(priorityWith([activate(3, true)]), {}, at('preCombatMain'))).toBe(true);
  });

  it('holds after a spell of its own resolves while an ability can be activated', () => {
    expect(
      shouldAutoPass(priorityWith([activate(3, false)]), {}, at('preCombatMain', 0, [], true)),
    ).toBe(false);
    expect(shouldAutoPass(priorityWith([activate(3, false)]), {}, at('postCombatMain'))).toBe(
      false,
    );
    expect(shouldAutoPass(priorityWith([activate(3, false)]), {}, at('endStep', 1))).toBe(false);
    expect(shouldAutoPass(priorityWith([activate(3, false)]), {}, at('declareAttackers', 1))).toBe(
      false,
    );
  });

  it('never passes another kind of choice, or no request', () => {
    expect(shouldAutoPass(mulligan, {}, at('upkeep'))).toBe(false);
    expect(shouldAutoPass(null, {}, at('upkeep'))).toBe(false);
  });

  it('holds at the default stops of its own turn only', () => {
    const own: Step[] = [
      'preCombatMain',
      'declareBlockers',
      'firstStrikeCombatDamage',
      'postCombatMain',
    ];
    for (const step of own) expect(shouldAutoPass(priority([7]), {}, at(step))).toBe(false);
    const passed: Step[] = [
      'upkeep',
      'draw',
      'beginningOfCombat',
      'declareAttackers',
      'combatDamage',
      'endOfCombat',
      'endStep',
    ];
    for (const step of passed) expect(shouldAutoPass(priority([7]), {}, at(step))).toBe(true);
  });

  it("holds at the default stops of an opponent's turn only", () => {
    const stops: Step[] = [
      'declareAttackers',
      'declareBlockers',
      'firstStrikeCombatDamage',
      'endStep',
    ];
    for (const step of stops) expect(shouldAutoPass(priority([7]), {}, at(step, 1))).toBe(false);
    const passed: Step[] = [
      'upkeep',
      'draw',
      'preCombatMain',
      'beginningOfCombat',
      'combatDamage',
      'endOfCombat',
      'postCombatMain',
    ];
    for (const step of passed) expect(shouldAutoPass(priority([7]), {}, at(step, 1))).toBe(true);
  });

  it('passes over its own spell, and holds for an opponent spell or after a resolution', () => {
    expect(shouldAutoPass(priority([7]), {}, at('preCombatMain', 0, [spellBy(0)]))).toBe(true);
    expect(shouldAutoPass(priority([7]), {}, at('upkeep', 1, [spellBy(1)]))).toBe(false);
    expect(shouldAutoPass(priority([7]), {}, at('upkeep', 0, [spellBy(0)], true))).toBe(false);
    expect(shouldAutoPass(priority([]), {}, at('upkeep', 1, [spellBy(1)]))).toBe(true);
  });

  it('holds priority for a controlled player when the controlling seat has full control', () => {
    const controlledContext: PriorityContext = {
      ...at('upkeep', 0),
      players: [{ controlledBy: 1 }, { controlledBy: null }],
    };
    expect(shouldAutoPass(priority([]), { 1: true }, controlledContext)).toBe(false);
    expect(shouldAutoPass(priority([]), {}, controlledContext)).toBe(true);
  });
});

describe('useFullControl', () => {
  const press = (type: 'keydown' | 'keyup', init: KeyboardEventInit) => {
    act(() => {
      window.dispatchEvent(new KeyboardEvent(type, init));
    });
  };
  const chord = () => {
    press('keydown', { key: 'Control', ctrlKey: true });
    press('keydown', { key: 'Shift', ctrlKey: true, shiftKey: true });
    press('keyup', { key: 'Shift', ctrlKey: true });
    press('keyup', { key: 'Control' });
  };

  it('toggles the seat on view with Control and Shift, and leaves the others alone', () => {
    const { result, rerender } = renderHook(({ seat }) => useFullControl(seat), {
      initialProps: { seat: 0 },
    });
    chord();
    expect(result.current[0]).toEqual({ 0: true });

    rerender({ seat: 1 });
    chord();
    expect(result.current[0]).toEqual({ 0: true, 1: true });

    press('keydown', { key: 'Shift', shiftKey: true });
    press('keydown', { key: 'Control', ctrlKey: true, shiftKey: true });
    press('keyup', { key: 'Control', shiftKey: true });
    expect(result.current[0]).toEqual({ 0: true, 1: false });
  });

  it('ignores a chord with another key, such as Control+Shift+I', () => {
    const { result } = renderHook(() => useFullControl(0));
    press('keydown', { key: 'Control', ctrlKey: true });
    press('keydown', { key: 'Shift', ctrlKey: true, shiftKey: true });
    press('keydown', { key: 'I', ctrlKey: true, shiftKey: true });
    press('keyup', { key: 'I', ctrlKey: true, shiftKey: true });
    press('keyup', { key: 'Shift', ctrlKey: true });
    expect(result.current[0]).toEqual({});
  });

  it('does nothing on the shortcut when no seat is on view', () => {
    const { result } = renderHook(() => useFullControl(null));
    chord();
    expect(result.current[0]).toEqual({});
  });

  it('also toggles a seat from the returned function', () => {
    const { result } = renderHook(() => useFullControl(0));
    act(() => {
      result.current[1](2);
    });
    expect(result.current[0]).toEqual({ 2: true });
  });
});

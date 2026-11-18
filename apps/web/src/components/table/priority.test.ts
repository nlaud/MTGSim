import { act, renderHook } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import {
  playableLandIds,
  priorityHasActions,
  shouldAutoPass,
  useFullControlToggle,
} from './priority';

const priority = (landIds: number[]): DecisionRequest => ({
  kind: 'priority',
  seat: 0,
  actions: landIds.map((groupId) => ({ kind: 'playLand' as const, groupId })),
});

const mulligan: DecisionRequest = { kind: 'mulligan', seat: 1, mulliganCount: 0 };

describe('priorityHasActions', () => {
  it('follows the action list from the engine', () => {
    expect(priorityHasActions(priority([7]))).toBe(true);
    expect(priorityHasActions(priority([]))).toBe(false);
    expect(priorityHasActions(mulligan)).toBe(false);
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
  it('passes a priority with nothing to do unless full control is on', () => {
    expect(shouldAutoPass(priority([]), false)).toBe(true);
    expect(shouldAutoPass(priority([]), true)).toBe(false);
  });

  it('never passes when there is an action, another kind of choice, or no request', () => {
    expect(shouldAutoPass(priority([7]), false)).toBe(false);
    expect(shouldAutoPass(mulligan, false)).toBe(false);
    expect(shouldAutoPass(null, false)).toBe(false);
  });
});

describe('useFullControlToggle', () => {
  const press = (type: 'keydown' | 'keyup', init: KeyboardEventInit) => {
    act(() => {
      window.dispatchEvent(new KeyboardEvent(type, init));
    });
  };

  it('toggles on Control and Shift pressed together, in either order', () => {
    const { result } = renderHook(() => useFullControlToggle());
    expect(result.current[0]).toBe(false);

    press('keydown', { key: 'Control', ctrlKey: true });
    press('keydown', { key: 'Shift', ctrlKey: true, shiftKey: true });
    press('keyup', { key: 'Shift', ctrlKey: true });
    press('keyup', { key: 'Control' });
    expect(result.current[0]).toBe(true);

    press('keydown', { key: 'Shift', shiftKey: true });
    press('keydown', { key: 'Control', ctrlKey: true, shiftKey: true });
    press('keyup', { key: 'Control', shiftKey: true });
    expect(result.current[0]).toBe(false);
  });

  it('ignores a chord with another key, such as Control+Shift+I', () => {
    const { result } = renderHook(() => useFullControlToggle());
    press('keydown', { key: 'Control', ctrlKey: true });
    press('keydown', { key: 'Shift', ctrlKey: true, shiftKey: true });
    press('keydown', { key: 'I', ctrlKey: true, shiftKey: true });
    press('keyup', { key: 'I', ctrlKey: true, shiftKey: true });
    press('keyup', { key: 'Shift', ctrlKey: true });
    expect(result.current[0]).toBe(false);
  });

  it('also toggles from the returned function', () => {
    const { result } = renderHook(() => useFullControlToggle());
    act(() => {
      result.current[1]();
    });
    expect(result.current[0]).toBe(true);
  });
});

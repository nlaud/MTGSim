import { act, renderHook } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import { playableLandIds, priorityHasActions, shouldAutoPass, useFullControl } from './priority';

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
  it('passes a priority with nothing to do unless that seat has full control', () => {
    expect(shouldAutoPass(priority([]), {})).toBe(true);
    expect(shouldAutoPass(priority([]), { 0: true })).toBe(false);
    // Another seat's full control does not stop seat 0.
    expect(shouldAutoPass(priority([]), { 1: true })).toBe(true);
  });

  it('never passes when there is an action, another kind of choice, or no request', () => {
    expect(shouldAutoPass(priority([7]), {})).toBe(false);
    expect(shouldAutoPass(mulligan, {})).toBe(false);
    expect(shouldAutoPass(null, {})).toBe(false);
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

    // Shift first, then Control, toggles too.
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

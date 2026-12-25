import { act, renderHook } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import { makeGroupView } from './testGroups';
import {
  changedCopies,
  nextTimeChange,
  timeChangeLabel,
  timeTravelChoices,
  useTimeTravelPick,
} from './timeTravelPick';

const request = (options: [number, boolean][]): DecisionRequest => ({
  kind: 'chooseTimeTravel',
  seat: 0,
  options,
  sourceName: 'Test Clock',
  text: '',
});

describe('time travel changes', () => {
  it('cycles add, remove, no change', () => {
    const add = nextTimeChange(undefined);
    const remove = nextTimeChange(add);
    expect(add).toEqual({ add: 1, remove: 0 });
    expect(remove).toEqual({ add: 0, remove: 1 });
    expect(nextTimeChange(remove)).toBeUndefined();
  });

  it('repeats a pile once for each changed copy', () => {
    const changes = new Map([[4, { add: 2, remove: 1 }]]);
    expect(timeTravelChoices(changes)).toEqual([
      [4, true],
      [4, true],
      [4, false],
    ]);
    expect(changedCopies(changes)).toEqual(new Map([[4, '3']]));
    expect(timeChangeLabel({ add: 2, remove: 1 }, '3').text).toBe('+1 x2, -1 x1');
    expect(timeChangeLabel({ add: 0, remove: 1 }, '1')).toEqual({
      text: '-1 time',
      title: 'Loses a time counter',
    });
  });
});

describe('useTimeTravelPick', () => {
  it('sends the picks of the table when no card is exiled', () => {
    const send = vi.fn();
    const { result } = renderHook(() => useTimeTravelPick(request([[4, false]]), 7, send));
    expect(result.current.pickingOnBoard).toBe(true);
    act(() => {
      result.current.click(makeGroupView(4));
    });
    act(() => {
      result.current.confirmBoard();
    });
    expect(send).toHaveBeenCalledWith([[4, true]]);
  });

  it('asks for the exiled cards after the table and sends both together', () => {
    const send = vi.fn();
    const { result } = renderHook(() =>
      useTimeTravelPick(
        request([
          [4, false],
          [9, true],
        ]),
        7,
        send,
      ),
    );
    expect(result.current.exiled).toEqual([]);
    act(() => {
      result.current.click(makeGroupView(4, { qty: '3' }));
    });
    act(() => {
      result.current.setPile({ add: 0, remove: 2 });
    });
    act(() => {
      result.current.confirmBoard();
    });
    expect(send).not.toHaveBeenCalled();
    expect(result.current.pickingOnBoard).toBe(false);
    expect(result.current.exiled).toEqual([9]);
    act(() => {
      result.current.confirmExiled([[9, true]]);
    });
    expect(send).toHaveBeenCalledWith([
      [4, false],
      [4, false],
      [9, true],
    ]);
  });

  it('opens at the exiled cards when no permanent has a time counter', () => {
    const { result } = renderHook(() => useTimeTravelPick(request([[9, true]]), 7, vi.fn()));
    expect(result.current.pickingOnBoard).toBe(false);
    expect(result.current.exiled).toEqual([9]);
  });
});

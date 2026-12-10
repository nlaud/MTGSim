import { act, render, renderHook, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TableNotice } from './TableNotice';
import { NOTICE_MS, useTableNotice } from './useTableNotice';

describe('useTableNotice', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('shows the newest message and hides it after a moment', () => {
    const { result } = renderHook(() => useTableNotice());
    act(() => {
      result.current.notify('Not enough mana');
    });
    act(() => {
      result.current.notify('You do not have priority');
    });
    expect(result.current.notice?.text).toBe('You do not have priority');
    act(() => {
      vi.advanceTimersByTime(NOTICE_MS - 1);
    });
    expect(result.current.notice).not.toBeNull();
    act(() => {
      vi.advanceTimersByTime(1);
    });
    expect(result.current.notice).toBeNull();
  });

  it('shows the same message again as a new one', () => {
    const { result } = renderHook(() => useTableNotice());
    act(() => {
      result.current.notify('Not enough mana');
    });
    const first = result.current.notice?.id;
    act(() => {
      result.current.notify('Not enough mana');
    });
    expect(result.current.notice?.id).not.toBe(first);
  });
});

describe('TableNotice', () => {
  it('says the message in an alert region that is always there', () => {
    const { rerender } = render(<TableNotice notice={null} />);
    expect(screen.getByRole('alert')).toBeEmptyDOMElement();
    rerender(<TableNotice notice={{ id: 1, text: 'That is not allowed' }} />);
    expect(screen.getByRole('alert')).toHaveTextContent('That is not allowed');
  });
});

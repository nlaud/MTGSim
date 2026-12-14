import { act, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import * as api from '../api';
import type { CardStatusResponse } from '../generated/CardStatusResponse';
import { useCardData } from './useCardData';

const updating: CardStatusResponse = {
  state: 'updating',
  cardDataDate: '2026-11-16',
  lastCheckTime: null,
  progress: {
    phase: 'importing',
    bytesDone: 0n,
    bytesTotal: null,
    fileIndex: 3,
    fileCount: 3,
    currentFile: null,
  },
  lastError: null,
};

describe('useCardData', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.spyOn(api, 'fetchEngineVersion').mockResolvedValue('0.1.0');
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('keeps one status request open at a time while an update runs', async () => {
    let release: (status: CardStatusResponse) => void = () => undefined;
    const status = vi
      .spyOn(api, 'fetchCardStatus')
      .mockResolvedValueOnce(updating)
      .mockImplementationOnce(
        () =>
          new Promise<CardStatusResponse>((resolve) => {
            release = resolve;
          }),
      )
      .mockResolvedValue({ ...updating, state: 'ready', progress: null });

    renderHook(() => useCardData());
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(status).toHaveBeenCalledTimes(1);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(800);
    });
    expect(status).toHaveBeenCalledTimes(2);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(10_000);
    });
    expect(status).toHaveBeenCalledTimes(2);

    await act(async () => {
      release(updating);
      await vi.advanceTimersByTimeAsync(800);
    });
    expect(status).toHaveBeenCalledTimes(3);
  });
});

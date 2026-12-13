import { useCallback, useRef } from 'react';

export function useLatestRequestWins() {
  const latestRef = useRef(0);
  return useCallback(
    async <T>(request: Promise<T>, onLatest: (value: T) => void): Promise<void> => {
      const id = ++latestRef.current;
      const value = await request;
      if (id === latestRef.current) {
        onLatest(value);
      }
    },
    [],
  );
}

import { useEffect, useRef, useState } from 'react';

interface NumberedEvent {
  seq: number;
}

export function useFreshEvents<E extends NumberedEvent>(events: E[], showMs: number): E[] {
  const lastSeen = useRef<number | null>(null);
  const [shown, setShown] = useState<{ event: E; at: number }[]>([]);

  useEffect(() => {
    const newest = events.at(-1)?.seq ?? -1;
    if (lastSeen.current === null) {
      lastSeen.current = newest;
      return;
    }
    const seen = lastSeen.current;
    const fresh = events.filter((event) => event.seq > seen);
    lastSeen.current = Math.max(seen, newest);
    if (fresh.length === 0) return;
    const at = Date.now();
    setShown((prev) => [...prev, ...fresh.map((event) => ({ event, at }))]);
    window.setTimeout(() => {
      setShown((prev) => prev.filter((s) => Date.now() - s.at < showMs));
    }, showMs + 50);
  }, [events, showMs]);

  return shown.map(({ event }) => event);
}

import { useCallback, useEffect, useRef, useState } from 'react';

/** How long a notice stays on the table. */
export const NOTICE_MS = 4000;

/** One message for the player, with an id so the same text said again shows again. */
export interface Notice {
  id: number;
  text: string;
}

/**
 * The one message line of the table: why a card cannot be played, why the server refused an
 * action, why a loop shortcut failed. Each new message replaces the one before, and goes away
 * by itself after a moment.
 */
export function useTableNotice(): {
  notice: Notice | null;
  notify: (text: string) => void;
  clear: () => void;
} {
  const [notice, setNotice] = useState<Notice | null>(null);
  const nextId = useRef(0);
  const timer = useRef<number | null>(null);
  const stop = () => {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
  };
  const notify = useCallback((text: string) => {
    stop();
    nextId.current += 1;
    setNotice({ id: nextId.current, text });
    timer.current = window.setTimeout(() => {
      timer.current = null;
      setNotice(null);
    }, NOTICE_MS);
  }, []);
  const clear = useCallback(() => {
    stop();
    setNotice(null);
  }, []);
  useEffect(() => stop, []);
  return { notice, notify, clear };
}

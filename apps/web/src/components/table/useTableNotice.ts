import { useCallback, useEffect, useRef, useState } from 'react';

export const NOTICE_MS = 4000;

export interface Notice {
  id: number;
  text: string;
}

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

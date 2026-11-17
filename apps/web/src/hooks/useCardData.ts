import { useCallback, useEffect, useRef, useState } from 'react';
import { fetchCardStatus, fetchEngineVersion, triggerCardUpdate } from '../api';
import type { CardStatusResponse } from '../generated/CardStatusResponse';

/** The pause between the end of one status request and the start of the next. */
const POLL_INTERVAL_MS = 750;

export interface CardDataContextValue {
  engineVersion: string | null;
  cardStatus: CardStatusResponse | null;
  serverError: string | null;
  isChecking: boolean;
  notice: string | null;
  startUpdate: () => Promise<void>;
  refreshStatus: () => Promise<void>;
}

export function useCardData(): CardDataContextValue {
  const [engineVersion, setEngineVersion] = useState<string | null>(null);
  const [cardStatus, setCardStatus] = useState<CardStatusResponse | null>(null);
  const [serverError, setServerError] = useState<string | null>(null);
  const [isChecking, setIsChecking] = useState<boolean>(false);
  const [notice, setNotice] = useState<string | null>(null);

  const lastStateRef = useRef<string | null>(null);
  const noticeTimerRef = useRef<number | null>(null);

  const fetchStatus = useCallback(async (): Promise<CardStatusResponse | null> => {
    try {
      const status = await fetchCardStatus();
      setCardStatus(status);
      setServerError(null);

      if (lastStateRef.current === 'updating' && status.state === 'ready') {
        setNotice('Card data is up to date.');
        if (noticeTimerRef.current !== null) {
          window.clearTimeout(noticeTimerRef.current);
        }
        noticeTimerRef.current = window.setTimeout(() => {
          setNotice(null);
        }, 4000);
      }
      lastStateRef.current = status.state;
      return status;
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : 'Cannot reach the server';
      setServerError(msg);
      return null;
    }
  }, []);

  useEffect(() => {
    let ignore = false;
    fetchEngineVersion()
      .then((v) => {
        if (!ignore) {
          setEngineVersion(v);
        }
      })
      .catch((err: unknown) => {
        if (!ignore) {
          const msg = err instanceof Error ? err.message : 'Cannot reach the server';
          setServerError(msg);
        }
      });

    fetchCardStatus()
      .then((status) => {
        if (!ignore) {
          setCardStatus(status);
          setServerError(null);
          lastStateRef.current = status.state;
        }
      })
      .catch((err: unknown) => {
        if (!ignore) {
          const msg = err instanceof Error ? err.message : 'Cannot reach the server';
          setServerError(msg);
        }
      });

    return () => {
      ignore = true;
    };
  }, []);

  // While an update runs, ask for the status again a moment after each answer. Only one request
  // is ever open, so a slow answer never piles up requests that block the page's other requests.
  useEffect(() => {
    if (cardStatus?.state !== 'updating') {
      return;
    }
    let cancelled = false;
    let timer: number | undefined;
    const poll = async () => {
      await fetchStatus();
      if (!cancelled) {
        timer = window.setTimeout(() => void poll(), POLL_INTERVAL_MS);
      }
    };
    timer = window.setTimeout(() => void poll(), POLL_INTERVAL_MS);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [cardStatus?.state, fetchStatus]);

  const startUpdate = useCallback(async () => {
    setIsChecking(true);
    setNotice(null);
    try {
      await triggerCardUpdate();
      await fetchStatus();
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : 'Failed to start card update';
      setServerError(msg);
    } finally {
      setIsChecking(false);
    }
  }, [fetchStatus]);

  return {
    engineVersion,
    cardStatus,
    serverError,
    isChecking,
    notice,
    startUpdate,
    refreshStatus: async () => {
      await fetchStatus();
    },
  };
}

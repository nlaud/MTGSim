import { useEffect, useState } from 'react';
import { listFormats } from '../api';
import type { FormatInfo } from '../generated/FormatInfo';

/** The formats of the server, or `null` until they arrive (or when the server cannot list them). */
export function useFormats(): FormatInfo[] | null {
  const [formats, setFormats] = useState<FormatInfo[] | null>(null);
  useEffect(() => {
    let cancelled = false;
    listFormats().then(
      (list) => {
        if (!cancelled && Array.isArray(list) && list.every((f) => typeof f.key === 'string')) {
          setFormats(list);
        }
      },
      () => {
        // The forms fall back to the common seat counts.
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);
  return formats;
}

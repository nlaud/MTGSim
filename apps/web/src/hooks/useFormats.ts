import { useEffect, useState } from 'react';
import { listFormats } from '../api';
import type { FormatInfo } from '../generated/FormatInfo';
import { ignoreFailure } from '../ignoreFailure';

export function useFormats(): FormatInfo[] | null {
  const [formats, setFormats] = useState<FormatInfo[] | null>(null);
  useEffect(() => {
    let cancelled = false;
    listFormats().then((list) => {
      if (!cancelled && Array.isArray(list) && list.every((f) => typeof f.key === 'string')) {
        setFormats(list);
      }
    }, ignoreFailure);
    return () => {
      cancelled = true;
    };
  }, []);
  return formats;
}

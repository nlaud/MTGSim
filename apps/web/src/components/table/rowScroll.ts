import { useCallback, useLayoutEffect, useRef } from 'react';
import type { RefCallback } from 'react';

export function rowOverflows(row: HTMLElement): boolean {
  const first = row.firstElementChild;
  const last = row.lastElementChild;
  if (!(first instanceof HTMLElement) || !(last instanceof HTMLElement)) return false;
  const rowStyle = getComputedStyle(row);
  const room =
    row.clientWidth - parseFloat(rowStyle.paddingLeft) - parseFloat(rowStyle.paddingRight);
  const start = first.offsetLeft - parseFloat(getComputedStyle(first).marginLeft);
  const end = last.offsetLeft + last.offsetWidth + parseFloat(getComputedStyle(last).marginRight);
  // offsetLeft and offsetWidth are whole pixels, so allow one pixel of rounding.
  return end - start > room + 1;
}

function mark(row: HTMLElement): void {
  row.toggleAttribute('data-scrolls', rowOverflows(row));
}

export function useRowScroll(): RefCallback<HTMLElement> {
  const rows = useRef(new Set<HTMLElement>());
  const observer = useRef<ResizeObserver | null>(null);

  const ref = useCallback((row: HTMLElement | null) => {
    if (!row) return;
    observer.current ??= new ResizeObserver((entries) => {
      for (const entry of entries) {
        if (entry.target instanceof HTMLElement) mark(entry.target);
      }
    });
    rows.current.add(row);
    observer.current.observe(row);
    mark(row);
    return () => {
      rows.current.delete(row);
      observer.current?.unobserve(row);
    };
  }, []);

  useLayoutEffect(() => {
    for (const row of rows.current) mark(row);
  });

  return ref;
}

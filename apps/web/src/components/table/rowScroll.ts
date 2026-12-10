import { useCallback, useLayoutEffect, useRef } from 'react';
import type { RefCallback } from 'react';

/**
 * Whether the tiles of a row take more width than the row has. It measures the boxes the
 * tiles take in the layout, which leave out how they are drawn: a card that turns as it taps
 * or untaps covers more width on screen while it turns, and that must not make the row scroll.
 */
export function rowOverflows(row: HTMLElement): boolean {
  const first = row.firstElementChild;
  const last = row.lastElementChild;
  if (!(first instanceof HTMLElement) || !(last instanceof HTMLElement)) return false;
  const rowStyle = getComputedStyle(row);
  const room =
    row.clientWidth - parseFloat(rowStyle.paddingLeft) - parseFloat(rowStyle.paddingRight);
  // Both tiles move by the same scroll, so their distance does not change with it.
  const start = first.offsetLeft - parseFloat(getComputedStyle(first).marginLeft);
  const end = last.offsetLeft + last.offsetWidth + parseFloat(getComputedStyle(last).marginRight);
  // offsetLeft and offsetWidth are whole pixels, so allow one pixel of rounding.
  return end - start > room + 1;
}

function mark(row: HTMLElement): void {
  row.toggleAttribute('data-scrolls', rowOverflows(row));
}

/**
 * A ref for each row of battlefield tiles. It marks a row whose tiles do not fit with
 * `data-scrolls`, and only such a row scrolls sideways. A row whose tiles fit lets its cards
 * reach past its edges, so a card that turns shows whole and brings no scroll bar.
 *
 * The rows are measured after each render, since the tiles come, go and turn with the game,
 * and when a row changes size, as the window does. Each row stops being observed when it
 * leaves the page, so the observer holds nothing after the seat is gone.
 */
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

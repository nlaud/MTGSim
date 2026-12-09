import { useEffect } from 'react';

/** The strips of cards on the table that scroll only sideways. */
const STRIPS = '.hand, .row, .revealed-hand-row';

/** Pixels per line, for a mouse that reports its wheel in lines (Firefox). */
const LINE_PX = 40;

/**
 * A plain mouse wheel scrolls a strip of cards that is wider than its place, so a mouse
 * without a sideways wheel reaches every card. A trackpad and Shift with the wheel already
 * scroll sideways, and Ctrl with the wheel zooms the page: both stay as they are.
 */
export function useSidewaysWheel(): void {
  useEffect(() => {
    const onWheel = (e: WheelEvent) => {
      if (e.defaultPrevented || e.ctrlKey || e.shiftKey || e.deltaX !== 0) return;
      const strip = e.target instanceof Element ? e.target.closest(STRIPS) : null;
      if (!strip || strip.scrollWidth <= strip.clientWidth) return;
      e.preventDefault();
      strip.scrollLeft += e.deltaMode === WheelEvent.DOM_DELTA_LINE ? e.deltaY * LINE_PX : e.deltaY;
    };
    // React listens to the wheel passively, so it cannot hold the event back.
    window.addEventListener('wheel', onWheel, { passive: false });
    return () => {
      window.removeEventListener('wheel', onWheel);
    };
  }, []);
}

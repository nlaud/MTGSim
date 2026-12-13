import { useEffect } from 'react';

const STRIPS = '.hand, .row[data-scrolls], .revealed-hand-row';

const LINE_PX = 40;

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

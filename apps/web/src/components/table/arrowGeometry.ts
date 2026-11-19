export interface Point {
  x: number;
  y: number;
}

/** Space between an arrow end and the outline of what it points at. */
const GAP_PX = 6;

/**
 * The point where the line from the middle of `rect` toward `toward` leaves the rectangle,
 * pushed `gap` pixels further out, so arrows start and end at edges instead of over text.
 */
export function edgePoint(rect: DOMRect, toward: Point, gap = GAP_PX): Point {
  const cx = rect.left + rect.width / 2;
  const cy = rect.top + rect.height / 2;
  const dx = toward.x - cx;
  const dy = toward.y - cy;
  if (dx === 0 && dy === 0) return { x: cx, y: cy };
  const scaleX = dx === 0 ? Infinity : rect.width / 2 / Math.abs(dx);
  const scaleY = dy === 0 ? Infinity : rect.height / 2 / Math.abs(dy);
  const t = Math.min(scaleX, scaleY);
  const length = Math.hypot(dx, dy);
  const extra = gap / length;
  return { x: cx + dx * (t + extra), y: cy + dy * (t + extra) };
}

export function center(rect: DOMRect): Point {
  return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
}

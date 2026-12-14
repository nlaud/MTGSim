export interface Point {
  x: number;
  y: number;
}

const GAP_PX = 6;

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

export const STACK_HEAD_PX = 7;

export function stackLinkPath(
  from: { x: number; y: number },
  to: { x: number; y: number },
): string {
  const bow = 10 + Math.min(Math.abs(to.y - from.y) / 12, 8);
  const x = from.x + 2;
  const tip = to.x + 2;
  const tail = tip + STACK_HEAD_PX + 1;
  const lean = Math.sign(to.y - from.y) * 4;
  const y1 = from.y + lean;
  const y2 = to.y - lean;
  const f = (n: number) => n.toFixed(1);
  return `M ${f(x)} ${f(y1)} C ${f(x + bow)} ${f(y1)}, ${f(x + bow)} ${f(y2)}, ${f(tail)} ${f(y2)} L ${f(tip)} ${f(y2)}`;
}

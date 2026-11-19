import { describe, expect, it } from 'vitest';
import { edgePoint } from './arrowGeometry';

const rect = (left: number, top: number, width: number, height: number) =>
  new DOMRect(left, top, width, height);

describe('edgePoint', () => {
  it('leaves through the side that faces the other point', () => {
    expect(edgePoint(rect(0, 0, 100, 20), { x: -400, y: 10 }, 0)).toEqual({ x: 0, y: 10 });
    expect(edgePoint(rect(0, 0, 100, 20), { x: 50, y: 500 }, 0)).toEqual({ x: 50, y: 20 });
  });

  it('keeps a gap outside the outline', () => {
    const p = edgePoint(rect(0, 0, 100, 20), { x: 50, y: 500 }, 6);
    expect(p.x).toBeCloseTo(50);
    expect(p.y).toBeCloseTo(26);
  });
});

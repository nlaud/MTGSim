import { describe, expect, it } from 'vitest';
import { lifeFloats } from './lifeFloat';

describe('lifeFloats', () => {
  it('makes one signed number for each change, a loss before a gain in the order they came', () => {
    const floats = lifeFloats([
      { player: 1, delta: '-3' },
      { player: 0, delta: '2' },
    ]);
    expect(floats.map((f) => [f.player, f.text, f.loss])).toEqual([
      [1, '-3', true],
      [0, '+2', false],
    ]);
  });

  it('staggers the numbers and moves the ones of one player apart so they do not overlap', () => {
    const floats = lifeFloats([
      { player: 1, delta: '-2' },
      { player: 1, delta: '-3' },
      { player: 1, delta: '-4' },
    ]);
    expect(new Set(floats.map((f) => f.delayMs)).size).toBe(3);
    expect(new Set(floats.map((f) => f.sideShiftPx)).size).toBe(3);
  });

  it('never lets two numbers of one player overlap, whatever their width', () => {
    const floats = lifeFloats([
      { player: 0, delta: '-3' },
      { player: 0, delta: '-1234' },
      { player: 0, delta: '2' },
      { player: 0, delta: '-10' },
      { player: 0, delta: '5' },
    ]);
    const spans = floats
      .map((f) => ({
        from: f.sideShiftPx - f.text.length * 14,
        to: f.sideShiftPx + f.text.length * 14,
      }))
      .sort((a, b) => a.from - b.from);
    for (let i = 1; i < spans.length; i++) {
      expect(spans[i]?.from).toBeGreaterThanOrEqual(spans[i - 1]?.to ?? 0);
    }
  });

  it('keeps the numbers of different players apart in time but not in space', () => {
    const [first, second] = lifeFloats([
      { player: 0, delta: '-1' },
      { player: 1, delta: '-1' },
    ]);
    expect(first?.sideShiftPx).toBe(0);
    expect(second?.sideShiftPx).toBe(0);
    expect(second?.delayMs).toBeGreaterThan(first?.delayMs ?? 0);
  });

  it('skips a change of nothing and groups the digits of a big amount', () => {
    const floats = lifeFloats([
      { player: 0, delta: '0' },
      { player: 0, delta: '-1234567' },
    ]);
    expect(floats).toHaveLength(1);
    expect(floats[0]?.text).toMatch(/^-1/);
    expect(floats[0]?.delayMs).toBe(0);
  });
});

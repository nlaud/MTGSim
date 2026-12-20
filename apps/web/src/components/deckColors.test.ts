import { describe, expect, it } from 'vitest';
import type { ColorWeights } from '../generated/ColorWeights';
import { assignDeckColors, NO_COLOR_WEIGHTS } from './deckColors';

const w = (weights: Partial<ColorWeights>): ColorWeights => ({ ...NO_COLOR_WEIGHTS, ...weights });

const PURE = {
  white: w({ white: 10 }),
  blue: w({ blue: 10 }),
  black: w({ black: 10 }),
  red: w({ red: 10 }),
  green: w({ green: 10 }),
  colorless: w({ colorless: 10 }),
};

function oklab(hex: string): number[] {
  const [r = 0, g = 0, b = 0] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function distance(a: string, b: string): number {
  const [l1 = 0, a1 = 0, b1 = 0] = oklab(a);
  const [l2 = 0, a2 = 0, b2 = 0] = oklab(b);
  return 100 * Math.hypot(l1 - l2, a1 - a2, b1 - b2);
}

describe('assignDeckColors', () => {
  it('gives a deck of one color the same base value every time', () => {
    const [first] = assignDeckColors([PURE.red]);
    const [second] = assignDeckColors([PURE.blue, PURE.green, PURE.red]).slice(2);
    expect(first).toBe(second);
  });

  it('gives each of the six colors its own value', () => {
    const colors = assignDeckColors(Object.values(PURE));
    expect(new Set(colors).size).toBe(6);
  });

  it('is the same for the same weights', () => {
    const weights = [PURE.red, w({ red: 4, blue: 6 }), PURE.red, PURE.blue, w({ green: 1 })];
    expect(assignDeckColors(weights)).toEqual(assignDeckColors(weights));
  });

  it.each([2, 3, 6, 12, 18, 30])('gives %i decks distinct colors', (count) => {
    const kinds = Object.values(PURE);
    const weights = Array.from({ length: count }, (_, i) => kinds[i % 3]);
    const colors = assignDeckColors(weights.map((x) => x ?? NO_COLOR_WEIGHTS));
    expect(new Set(colors).size).toBe(count);
  });

  it('keeps the first 18 decks well apart, however they are mixed', () => {
    const weights = Array.from({ length: 18 }, (_, i) =>
      w({ red: 1 + (i % 4), blue: i % 3, white: i % 5 === 0 ? 3 : 0 }),
    );
    const colors = assignDeckColors(weights);
    for (let i = 0; i < colors.length; i++) {
      for (let j = i + 1; j < colors.length; j++) {
        expect(distance(colors[i] ?? '', colors[j] ?? '')).toBeGreaterThan(5.5);
      }
    }
  });

  it('gives the base value to the deck that depends on the color most', () => {
    const [focused, spread] = assignDeckColors([w({ blue: 12 }), w({ blue: 5, red: 5 })]);
    const [alone] = assignDeckColors([PURE.blue]);
    expect(focused).toBe(alone);
    expect(spread).not.toBe(alone);
    const [swappedSpread, swappedFocused] = assignDeckColors([
      w({ blue: 5, red: 5 }),
      w({ blue: 12 }),
    ]);
    expect(swappedFocused).toBe(alone);
    expect(swappedSpread).toBe(spread);
  });

  it('gives the other deck a shade of the same color before a color it does not use', () => {
    const [, second] = assignDeckColors([PURE.red, PURE.red]);
    const [firstBlue] = assignDeckColors([PURE.blue]);
    const [base] = assignDeckColors([PURE.red]);
    expect(second).not.toBe(base);
    expect(second).not.toBe(firstBlue);
    const three = assignDeckColors([PURE.red, PURE.red, PURE.red]);
    expect(three.every((c) => c !== firstBlue)).toBe(true);
  });

  it('runs through every shade of a used color before a color it does not use', () => {
    const five = assignDeckColors(Array.from({ length: 5 }, () => PURE.red));
    const otherBases = [PURE.white, PURE.blue, PURE.black, PURE.green, PURE.colorless].map(
      (pure) => assignDeckColors([pure])[0],
    );
    expect(new Set(five).size).toBe(5);
    expect(five.filter((c) => otherBases.includes(c))).toEqual([]);
  });

  it('follows the main color first and the other used colors after it', () => {
    const [mixed] = assignDeckColors([w({ green: 3, black: 9 })]);
    expect(mixed).toBe(assignDeckColors([PURE.black])[0]);
    const taken = assignDeckColors([PURE.black, PURE.black, PURE.black]);
    const [fourth] = assignDeckColors([
      PURE.black,
      PURE.black,
      PURE.black,
      w({ black: 9, green: 3 }),
    ]).slice(3);
    expect(taken).not.toContain(fourth);
    expect(fourth).toBe(assignDeckColors([PURE.green])[0]);
  });

  it('draws a deck with no colored symbols in gray', () => {
    expect(assignDeckColors([NO_COLOR_WEIGHTS])).toEqual(assignDeckColors([PURE.colorless]));
  });

  it('handles no decks', () => {
    expect(assignDeckColors([])).toEqual([]);
  });
});

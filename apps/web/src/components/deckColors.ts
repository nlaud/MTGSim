import type { ColorWeights } from '../generated/ColorWeights';

const HUES = ['white', 'blue', 'black', 'red', 'green', 'gray'] as const;
type Hue = (typeof HUES)[number];

// One ladder for each Magic color: the base value, a lighter and a darker shade, then a second,
// further pair. Checked on the dark page background (#12161b): every value has 3:1 contrast, and
// every two values are at least 5.7 apart in OKLab (times 100), the first three of each ladder at
// least 10. White and gray stay near-neutral by design, so the key names carry their identity.
const LADDERS: Record<Hue, readonly string[]> = {
  white: ['#f2ebd1', '#edca71', '#db9d4f', '#fefcf4', '#a87c51'],
  blue: ['#449df0', '#80cdff', '#0f74c5', '#21c3ee', '#6e7ed7'],
  black: ['#ab82d8', '#d9b4ff', '#835bae', '#9eaafb', '#ad6ba9'],
  red: ['#ef675c', '#ff9e90', '#c13c36', '#f188cc', '#ce587d'],
  green: ['#3bb360', '#7ce194', '#008a39', '#a2bf4d', '#00a17f'],
  gray: ['#989898', '#c7c7c7', '#717171', '#b1b1b1', '#868686'],
};

const SHADE_TIERS = [
  [0, 1, 2],
  [3, 4],
] as const;

function hueWeight(weights: ColorWeights, hue: Hue): number {
  return hue === 'gray' ? weights.colorless : weights[hue];
}

function usedHues(weights: ColorWeights): Hue[] {
  const used = HUES.filter((hue) => hueWeight(weights, hue) > 0).sort(
    (a, b) => hueWeight(weights, b) - hueWeight(weights, a),
  );
  return used.length > 0 ? used : ['gray'];
}

function candidates(weights: ColorWeights): string[] {
  const used = usedHues(weights);
  const unused = HUES.filter((hue) => !used.includes(hue));
  return [used, unused].flatMap((hues) =>
    SHADE_TIERS.flatMap((tier) =>
      hues.flatMap((hue) => tier.map((shade) => LADDERS[hue][shade] ?? '')),
    ),
  );
}

function dependence(weights: ColorWeights): number {
  const total = HUES.reduce((sum, hue) => sum + hueWeight(weights, hue), 0);
  const [primary] = usedHues(weights);
  return total > 0 && primary !== undefined ? hueWeight(weights, primary) / total : 0;
}

/**
 * Gives every deck one color, in the order of `weights`.
 * A deck takes the first free value of its most used color, then the free shades of that color,
 * then the same for its other used colors, and last the colors it does not use.
 * The deck that depends most on its main color is served first, so it gets the base value.
 * Only the weights decide, so a run has the same colors on every visit.
 */
export function assignDeckColors(weights: readonly ColorWeights[]): string[] {
  const order = weights
    .map((w, index) => ({ w, index, share: dependence(w) }))
    .sort((a, b) => b.share - a.share || a.index - b.index);
  const taken = new Set<string>();
  const colors = new Array<string>(weights.length).fill('');
  for (const { w, index } of order) {
    const options = candidates(w);
    const color = options.find((c) => !taken.has(c)) ?? options[0] ?? LADDERS.gray[0] ?? '';
    taken.add(color);
    colors[index] = color;
  }
  return colors;
}

export const NO_COLOR_WEIGHTS: ColorWeights = {
  white: 0,
  blue: 0,
  black: 0,
  red: 0,
  green: 0,
  colorless: 0,
};

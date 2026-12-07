export const MAX_STACKED_COPIES = 4;
export const STACK_STEP_PX = 13;

/**
 * Formats a quantity with standard digit grouping (e.g. 1,024 or 1,000,000,000,000).
 * Handles arbitrarily large decimal strings without converting to JavaScript numbers.
 */
export function formatQty(qty: string | number): string {
  const str = typeof qty === 'number' ? qty.toString() : qty;
  return str.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
}

/** A count of cards with its noun, such as "1 card" or "1,000 cards". */
export function formatCards(qty: string | number): string {
  return `${formatQty(qty)} ${String(qty) === '1' ? 'card' : 'cards'}`;
}

/**
 * Computes how many visual card layers to draw (at most maxCopies).
 */
export function getStackLayers(count: string | number, maxCopies = MAX_STACKED_COPIES): number {
  if (typeof count === 'number') {
    return Math.max(1, Math.min(count, maxCopies));
  }
  if (count.length > 1) {
    return maxCopies;
  }
  const n = parseInt(count, 10);
  return isNaN(n) ? 1 : Math.max(1, Math.min(n, maxCopies));
}

/**
 * Tests whether a count exceeds a given threshold without losing precision for large counts.
 */
export function isCountGreaterThan(count: string | number, threshold: number): boolean {
  if (typeof count === 'number') {
    return count > threshold;
  }
  if (count.length > 15) {
    return true;
  }
  return Number(count) > threshold;
}

/**
 * Adds the quantities of several groups exactly, whatever their size.
 * Quantities are decimal strings and can pass 2^53, so the sum uses BigInt.
 */
export function sumQty(groups: readonly { qty: string }[]): string {
  let total = 0n;
  for (const g of groups) {
    try {
      total += BigInt(g.qty);
    } catch {
      // A malformed quantity counts as nothing.
    }
  }
  return total.toString();
}

/** Puts digit grouping on every run of four or more digits in a line of text. */
export function groupDigitsInText(text: string): string {
  return text.replace(/\d{4,}/g, (run) => formatQty(run));
}

/**
 * Parses a count that a player typed, with optional digit grouping.
 * Returns null when the text is not a whole number.
 */
export function parseCount(text: string): bigint | null {
  const clean = text.replace(/[,_\s]/g, '');
  if (!/^\d+$/.test(clean)) return null;
  return BigInt(clean);
}

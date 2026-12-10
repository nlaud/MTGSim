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

const SHORT_SUFFIXES = ['', 'K', 'M', 'B', 'T'];

/**
 * A count short enough for a small badge: up to 999,999 in full, then with a suffix such as
 * "1.2M" or "99.9T", and past the trillions in powers of ten, such as "1.2e18". It cuts off
 * instead of rounding, so a count never looks bigger than it is.
 */
export function formatShortQty(qty: string | number): string {
  const str = typeof qty === 'number' ? qty.toString() : qty;
  if (!/^\d+$/.test(str) || str.length <= 6) return formatQty(str);
  const groups = Math.floor((str.length - 1) / 3);
  if (groups >= SHORT_SUFFIXES.length) {
    return `${str.charAt(0)}.${str.charAt(1)}e${(str.length - 1).toString()}`;
  }
  const whole = str.slice(0, str.length - groups * 3);
  const tenth = str.charAt(whole.length);
  const suffix = SHORT_SUFFIXES[groups] ?? '';
  return whole.length < 3 && tenth !== '0' ? `${whole}.${tenth}${suffix}` : `${whole}${suffix}`;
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

/**
 * Checks a count that the player typed in a form: a whole number from 1 up to the maximum, if
 * there is one. An empty field means 1. Returns the count as digits, or what is wrong.
 */
export function checkTypedCount(
  text: string,
  max?: string,
): { qty: string; error: null } | { qty: null; error: string } {
  if (text.trim() === '') return { qty: '1', error: null };
  const count = parseCount(text);
  if (count === null) return { qty: null, error: 'Enter a whole number, such as 3.' };
  if (count < 1n) return { qty: null, error: 'Enter 1 or more.' };
  if (max !== undefined && count > BigInt(max)) {
    return { qty: null, error: `There are only ${formatQty(max)}.` };
  }
  return { qty: count.toString(), error: null };
}

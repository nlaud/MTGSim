export const MAX_STACKED_COPIES = 4;
export const STACK_STEP_PX = 13;

export function formatQty(qty: string | number): string {
  const str = typeof qty === 'number' ? qty.toString() : qty;
  return str.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
}

const SHORT_SUFFIXES = ['', 'K', 'M', 'B', 'T'];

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

export function formatCards(qty: string | number): string {
  return `${formatQty(qty)} ${String(qty) === '1' ? 'card' : 'cards'}`;
}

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

export function isCountGreaterThan(count: string | number, threshold: number): boolean {
  if (typeof count === 'number') {
    return count > threshold;
  }
  if (count.length > 15) {
    return true;
  }
  return Number(count) > threshold;
}

export function sumQty(groups: readonly { qty: string }[]): string {
  let total = 0n;
  for (const g of groups) {
    try {
      total += BigInt(g.qty);
    } catch {}
  }
  return total.toString();
}

export function groupDigitsInText(text: string): string {
  return text.replace(/\d{4,}/g, (run) => formatQty(run));
}

export function parseCount(text: string): bigint | null {
  const clean = text.replace(/[,_\s]/g, '');
  if (!/^\d+$/.test(clean)) return null;
  return BigInt(clean);
}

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

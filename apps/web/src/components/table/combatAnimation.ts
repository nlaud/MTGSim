import type { CombatDamageEvent } from '../../generated/CombatDamageEvent';
import { ignoreFailure } from '../../ignoreFailure';

export const SMASH_DURATION_MS = 320;

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function findGroupElement(groupId: number): HTMLElement | null {
  return document.querySelector<HTMLElement>(`.bf-tile[data-group-id="${groupId.toString()}"]`);
}

function findTargetElement(target: CombatDamageEvent['target']): HTMLElement | null {
  if (target.kind === 'group') {
    return findGroupElement(target.value);
  }
  return document.querySelector<HTMLElement>(
    `.seat[data-seat="${target.value.toString()}"] .who .life`,
  );
}

export function newCombatDamage(
  before: readonly CombatDamageEvent[],
  after: readonly CombatDamageEvent[],
): CombatDamageEvent[] {
  const same = (a: CombatDamageEvent | undefined, b: CombatDamageEvent | undefined) =>
    JSON.stringify(a) === JSON.stringify(b);
  const keepsBefore = before.length <= after.length && before.every((e, i) => same(e, after[i]));
  return keepsBefore ? after.slice(before.length) : [...after];
}

export interface CombatStop {
  target: CombatDamageEvent['target'];
  dealt: string;
  taken: string | null;
}

export interface CombatCharge {
  source: number;
  stops: CombatStop[];
}

export function combatCharges(
  events: readonly CombatDamageEvent[],
  attackers: ReadonlySet<number>,
): CombatCharge[] {
  const used = new Set<number>();
  const charges: CombatCharge[] = [];
  const bySource = new Map<number, CombatCharge>();
  events.forEach((event, i) => {
    if (used.has(i) || !attackers.has(event.source)) return;
    used.add(i);
    let taken: string | null = null;
    if (event.target.kind === 'group') {
      const blocker = event.target.value;
      const back = events.findIndex(
        (e, j) =>
          !used.has(j) &&
          e.source === blocker &&
          e.target.kind === 'group' &&
          e.target.value === event.source,
      );
      if (back >= 0) {
        used.add(back);
        taken = events[back]?.amount ?? null;
      }
    }
    let charge = bySource.get(event.source);
    if (!charge) {
      charge = { source: event.source, stops: [] };
      bySource.set(event.source, charge);
      charges.push(charge);
    }
    charge.stops.push({ target: event.target, dealt: event.amount, taken });
  });
  events.forEach((event, i) => {
    if (!used.has(i)) {
      charges.push({
        source: event.source,
        stops: [{ target: event.target, dealt: event.amount, taken: null }],
      });
    }
  });
  return charges;
}

function floatDamage(el: HTMLElement, amount: string): void {
  const rect = el.getBoundingClientRect();
  const label = document.createElement('div');
  label.className = 'damage-float';
  label.textContent = `-${amount}`;
  label.style.left = `${(rect.left + rect.width / 2).toFixed(1)}px`;
  label.style.top = `${(rect.top + rect.height / 2).toFixed(1)}px`;
  document.body.appendChild(label);
  const anim = label.animate(
    [
      { transform: 'translate(-50%, -50%) scale(0.7)', opacity: 0 },
      { transform: 'translate(-50%, -90%) scale(1.15)', opacity: 1, offset: 0.25 },
      { transform: 'translate(-50%, -160%) scale(1)', opacity: 0 },
    ],
    { duration: 900, easing: 'ease-out' },
  );
  void anim.finished.finally(() => {
    label.remove();
  });
}

function hit(el: HTMLElement, amount: string | null): void {
  el.animate(
    [
      { filter: 'brightness(1)', transform: 'none' },
      {
        filter: 'brightness(1.6) drop-shadow(0 0 12px rgb(229 107 93 / 0.8))',
        transform: 'scale(0.96)',
        offset: 0.4,
      },
      { filter: 'brightness(1)', transform: 'none' },
    ],
    { duration: SMASH_DURATION_MS, easing: 'ease-out' },
  );
  if (amount !== null) floatDamage(el, amount);
}

function liftForCharge(el: HTMLElement): () => void {
  const row = el.closest<HTMLElement>('.row');
  const lanes = el.closest<HTMLElement>('.lanes');
  const scroll = row?.scrollLeft ?? 0;
  lanes?.classList.add('charging');
  if (row) {
    if (scroll > 0) {
      row.style.setProperty('--charge-scroll', `${scroll.toString()}px`);
      row.classList.add('scrolled');
    }
    row.classList.add('charging');
  }
  return () => {
    lanes?.classList.remove('charging');
    if (row) {
      row.classList.remove('charging', 'scrolled');
      row.style.removeProperty('--charge-scroll');
      row.scrollLeft = scroll;
    }
  };
}

const FIRST_LEG_MS = SMASH_DURATION_MS * 0.45;
const NEXT_LEG_MS = 240;
const RECOIL_MS = SMASH_DURATION_MS * 0.2;
const RETURN_MS = SMASH_DURATION_MS * 0.35;
const REACH = 0.55;

export async function playCombatDamageSmash(
  events: CombatDamageEvent[],
  attackers: ReadonlySet<number> = new Set(),
): Promise<void> {
  for (const charge of combatCharges(events, attackers)) {
    const sourceEl = findGroupElement(charge.source);
    if (!sourceEl) continue;
    const stops = charge.stops.flatMap((stop) => {
      const el = findTargetElement(stop.target);
      return el ? [{ ...stop, el }] : [];
    });
    if (stops.length === 0) continue;

    const sRect = sourceEl.getBoundingClientRect();
    const sx = sRect.left + sRect.width / 2;
    const sy = sRect.top + sRect.height / 2;
    const lunge = (el: HTMLElement) => {
      const r = el.getBoundingClientRect();
      return {
        x: (r.left + r.width / 2 - sx) * REACH,
        y: (r.top + r.height / 2 - sy) * REACH,
      };
    };
    const at = (x: number, y: number, scale: number) => ({
      left: `${x.toFixed(1)}px`,
      top: `${y.toFixed(1)}px`,
      scale: scale.toString(),
    });

    const arrivals = stops.map((_, i) => FIRST_LEG_MS + i * NEXT_LEG_MS);
    const lastArrival = arrivals[arrivals.length - 1] ?? FIRST_LEG_MS;
    const duration = lastArrival + RECOIL_MS + RETURN_MS;
    const last = lunge(stops[stops.length - 1]?.el ?? sourceEl);
    const easing = 'cubic-bezier(0.2, 0.8, 0.2, 1)';
    // The tile moves by left and top, not by a transform. The browser runs a transform on the
    // compositor, a frame ahead of the page, and the attack arrow, which the page draws from
    // the tile each frame, would come off the moving creature.
    const keyframes: Keyframe[] = [
      { ...at(0, 0, 1), easing },
      ...stops.map((stop, i) => {
        const { x, y } = lunge(stop.el);
        return { ...at(x, y, 1.08), offset: (arrivals[i] ?? 0) / duration, easing };
      }),
      {
        ...at(last.x * 0.8, last.y * 0.8, 1.02),
        offset: (lastArrival + RECOIL_MS) / duration,
        easing,
      },
      at(0, 0, 1),
    ];

    const putBack = liftForCharge(sourceEl);
    try {
      sourceEl.style.zIndex = '100';
      const sourceAnim = sourceEl.animate(keyframes, { duration });
      stops.forEach((stop, i) => {
        window.setTimeout(() => {
          hit(stop.el, stop.target.kind === 'player' ? null : stop.dealt);
          if (stop.taken !== null) hit(sourceEl, stop.taken);
        }, arrivals[i]);
      });
      await sourceAnim.finished.catch(ignoreFailure);
    } finally {
      sourceEl.style.zIndex = '';
      putBack();
    }

    await sleep(60);
  }
  await sleep(250);
}

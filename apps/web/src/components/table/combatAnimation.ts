import type { CombatDamageEvent } from '../../generated/CombatDamageEvent';

export const SMASH_DURATION_MS = 320;

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

/**
 * Finds the DOM element for the source group of combat damage.
 */
function findGroupElement(groupId: number): HTMLElement | null {
  return document.querySelector<HTMLElement>(`.bf-tile[data-group-id="${groupId.toString()}"]`);
}

/**
 * Finds the DOM element for the target of combat damage.
 */
function findTargetElement(target: CombatDamageEvent['target']): HTMLElement | null {
  if (target.kind === 'group') {
    return findGroupElement(target.value);
  }
  // The life total, not the whole seat header, which spans the width of the board.
  return document.querySelector<HTMLElement>(
    `.seat[data-seat="${target.value.toString()}"] .who .life`,
  );
}

/**
 * The combat damage that one view update adds. The game keeps the damage of the current
 * combat in every view, so an update that changes something else must not replay it.
 */
export function newCombatDamage(
  before: readonly CombatDamageEvent[],
  after: readonly CombatDamageEvent[],
): CombatDamageEvent[] {
  const same = (a: CombatDamageEvent | undefined, b: CombatDamageEvent | undefined) =>
    JSON.stringify(a) === JSON.stringify(b);
  const keepsBefore = before.length <= after.length && before.every((e, i) => same(e, after[i]));
  // A new combat started over with its own list.
  return keepsBefore ? after.slice(before.length) : [...after];
}

/** One stop of a charge: what the creature hits there, and what hits it back. */
export interface CombatStop {
  target: CombatDamageEvent['target'];
  /** Damage the target takes. */
  dealt: string;
  /** Damage the creature takes back from a blocker at this stop, if any. */
  taken: string | null;
}

/** One creature's part of combat: it moves through what it damages, in order. */
export interface CombatCharge {
  /** The creature that moves. */
  source: number;
  stops: CombatStop[];
}

/**
 * Turns damage events into charges. An attacker moves through each creature it damages in
 * damage assignment order, and then into the player it tramples over. A blocker's damage to
 * the attacker lands when the attacker reaches it, so the two trade hits at once. A blocker
 * moves on its own only when the attacker it blocks deals it no damage.
 */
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

/** Shows the damage an object takes as a number that rises and fades over it. */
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

/** Flashes an object that is hit and shows the damage it takes. */
function hit(el: HTMLElement, amount: string): void {
  try {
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
  } catch {
    // An element that left the page cannot animate.
  }
  floatDamage(el, amount);
}

/**
 * Lets a creature leave its row while it charges. A row clips its cards so that it can scroll
 * sideways, and each seat draws its lanes in page order, so a charge would be cut off at the
 * edge of its row or pass behind the cards of a seat drawn later. While the charge plays, the
 * row stops clipping and the lanes of the creature's seat draw in front of every other seat.
 * A row scrolled sideways keeps its scroll: its cards move back by the scroll, and it clips
 * only at its sides. Returns the function that puts the row and the lanes back.
 */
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

/** How long a charge takes to reach its first stop, and to move on to each later one. */
const FIRST_LEG_MS = SMASH_DURATION_MS * 0.45;
const NEXT_LEG_MS = 240;
/** The bounce after the last hit, and the way back. */
const RECOIL_MS = SMASH_DURATION_MS * 0.2;
const RETURN_MS = SMASH_DURATION_MS * 0.35;
/** How far toward each target the creature moves, so it slams into it without covering it. */
const REACH = 0.55;

/**
 * Plays the combat damage smash on the board as it was before the damage. Each attacker
 * moves through what it damages in assignment order: every blocker, then the player it
 * tramples over. Each target is hit as the attacker reaches it, and a blocker hits back at
 * the same moment. The caller shows the result (damage marked, creatures that died)
 * afterwards.
 */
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

    // The time each stop is reached, from the start of the charge.
    const arrivals = stops.map((_, i) => FIRST_LEG_MS + i * NEXT_LEG_MS);
    const lastArrival = arrivals[arrivals.length - 1] ?? FIRST_LEG_MS;
    const duration = lastArrival + RECOIL_MS + RETURN_MS;
    const last = lunge(stops[stops.length - 1]?.el ?? sourceEl);
    const easing = 'cubic-bezier(0.2, 0.8, 0.2, 1)';
    // The tile moves by left and top, not by a transform. The browser runs a transform on the
    // compositor, a frame ahead of the page, and the attack arrow, which the page draws from
    // the tile each frame, would come off the moving creature. It also keeps the transform
    // that pushes an attacker forward.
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
      // Each target takes its damage as the creature reaches it, and hits back at once.
      stops.forEach((stop, i) => {
        window.setTimeout(() => {
          hit(stop.el, stop.dealt);
          if (stop.taken !== null) hit(sourceEl, stop.taken);
        }, arrivals[i]);
      });
      await sourceAnim.finished;
    } catch {
      // An element that left the page cannot animate.
    } finally {
      sourceEl.style.zIndex = '';
      putBack();
    }

    await sleep(60);
  }
  // Let the last numbers rise before the board changes.
  await sleep(250);
}

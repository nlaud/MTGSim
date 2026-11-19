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

/** One blow of combat: a creature moves into what it damages, and both sides may be hurt. */
export interface CombatBlow {
  /** The creature that moves. */
  source: number;
  target: CombatDamageEvent['target'];
  /** Damage the target takes. */
  dealt: string;
  /** Damage the source takes back from a blocker in the same blow, if any. */
  taken: string | null;
}

/**
 * Turns damage events into blows. An attacker slams into its blocker, and the damage the
 * blocker deals back lands in the same blow, so the two creatures trade hits at once.
 * A blocker moves on its own only when the attacker it blocks deals it no damage.
 */
export function combatBlows(
  events: readonly CombatDamageEvent[],
  attackers: ReadonlySet<number>,
): CombatBlow[] {
  const used = new Set<number>();
  const blows: CombatBlow[] = [];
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
    blows.push({ source: event.source, target: event.target, dealt: event.amount, taken });
  });
  events.forEach((event, i) => {
    if (!used.has(i)) {
      blows.push({ source: event.source, target: event.target, dealt: event.amount, taken: null });
    }
  });
  return blows;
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
 * Plays the combat damage smash on the board as it was before the damage: each attacker
 * slams into what it damages in assignment order, and a blocker hits back in the same blow.
 * The caller shows the result (damage marked, creatures that died) afterwards.
 */
export async function playCombatDamageSmash(
  events: CombatDamageEvent[],
  attackers: ReadonlySet<number> = new Set(),
): Promise<void> {
  for (const blow of combatBlows(events, attackers)) {
    const sourceEl = findGroupElement(blow.source);
    const targetEl = findTargetElement(blow.target);
    if (!sourceEl || !targetEl) {
      continue;
    }

    const sRect = sourceEl.getBoundingClientRect();
    const tRect = targetEl.getBoundingClientRect();
    const dx = tRect.left + tRect.width / 2 - (sRect.left + sRect.width / 2);
    const dy = tRect.top + tRect.height / 2 - (sRect.top + sRect.height / 2);
    const lungeX = dx * 0.55;
    const lungeY = dy * 0.55;

    try {
      sourceEl.style.zIndex = '100';
      const sourceAnim = sourceEl.animate(
        [
          { transform: 'none' },
          {
            transform: `translate(${lungeX.toFixed(1)}px, ${lungeY.toFixed(1)}px) scale(1.08)`,
            offset: 0.45,
          },
          {
            transform: `translate(${(lungeX * 0.8).toFixed(1)}px, ${(lungeY * 0.8).toFixed(1)}px) scale(1.02)`,
            offset: 0.65,
          },
          { transform: 'none' },
        ],
        { duration: SMASH_DURATION_MS, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)' },
      );

      // At impact both sides take their damage.
      window.setTimeout(() => {
        hit(targetEl, blow.dealt);
        if (blow.taken !== null) {
          hit(sourceEl, blow.taken);
        }
      }, SMASH_DURATION_MS * 0.4);

      await sourceAnim.finished;
    } catch {
      // An element that left the page cannot animate.
    } finally {
      sourceEl.style.zIndex = '';
    }

    await sleep(60);
  }
  // Let the last numbers rise before the board changes.
  await sleep(250);
}

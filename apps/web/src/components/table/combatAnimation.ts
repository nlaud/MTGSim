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
  return document.querySelector<HTMLElement>(`.seat[data-seat="${target.value.toString()}"] .who`);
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

/**
 * Plays the combat damage smash animation: each creature that deals damage lunges into
 * what it damages in assignment order, hits it, and returns to its place.
 */
export async function playCombatDamageSmash(events: CombatDamageEvent[]): Promise<void> {
  if (events.length === 0) {
    return;
  }

  for (const event of events) {
    const sourceEl = findGroupElement(event.source);
    const targetEl = findTargetElement(event.target);
    if (!sourceEl || !targetEl) {
      continue;
    }

    const sRect = sourceEl.getBoundingClientRect();
    const tRect = targetEl.getBoundingClientRect();

    const dx = tRect.left + tRect.width / 2 - (sRect.left + sRect.width / 2);
    const dy = tRect.top + tRect.height / 2 - (sRect.top + sRect.height / 2);

    const lungeX = dx * 0.55;
    const lungeY = dy * 0.55;

    const sourceTiming = {
      duration: SMASH_DURATION_MS,
      easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)',
      fill: 'none' as const,
    };

    const targetTiming = {
      duration: SMASH_DURATION_MS,
      easing: 'ease-out',
      fill: 'none' as const,
    };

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
        sourceTiming,
      );

      // Hit effect on target around impact time
      window.setTimeout(() => {
        try {
          targetEl.animate(
            [
              { filter: 'brightness(1)', transform: 'none' },
              {
                filter: 'brightness(1.6) drop-shadow(0 0 12px rgba(239, 68, 68, 0.8))',
                transform: 'scale(0.96)',
                offset: 0.4,
              },
              { filter: 'brightness(1)', transform: 'none' },
            ],
            targetTiming,
          );
        } catch {
          // ignore animation abort
        }
      }, SMASH_DURATION_MS * 0.4);

      await sourceAnim.finished;
    } catch {
      // ignore animation abort
    } finally {
      sourceEl.style.zIndex = '';
    }

    await sleep(60);
  }
}

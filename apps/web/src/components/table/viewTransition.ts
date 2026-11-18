import { flushSync } from 'react-dom';

/**
 * The kinds of animated table changes. While one runs, the root element carries the
 * class `vt-<kind>`, and table.css gives the elements that should move a
 * view-transition-name for that kind only.
 * - `move`: a card goes from the hand to the battlefield, and the hand closes the gap.
 * - `pov`: the point of view changes, the seats glide to their new places and the
 *   hand slides out and in.
 */
export type TableTransitionKind = 'move' | 'pov';

interface TransitionHooks {
  /** Runs before the old state is captured, for example to name the card that leaves. */
  before?: () => void;
  /** Runs after the new state is in the DOM, for example to name where the card lands. */
  after?: () => void;
  /** Runs when the animation ends, to remove what `before` and `after` set. */
  cleanup?: () => void;
}

/**
 * Applies a React state change as an animated view transition, and resolves when the
 * animation ends. Without View Transitions support the change applies at once.
 */
export async function runTableTransition(
  kind: TableTransitionKind,
  update: () => void,
  hooks: TransitionHooks = {},
): Promise<void> {
  if (typeof document.startViewTransition !== 'function') {
    update();
    return;
  }
  const root = document.documentElement;
  root.classList.add(`vt-${kind}`);
  hooks.before?.();
  try {
    const transition = document.startViewTransition(() => {
      flushSync(update);
      hooks.after?.();
    });
    await transition.finished;
  } catch {
    // A skipped transition still applied the update. Nothing else to do.
  } finally {
    hooks.cleanup?.();
    root.classList.remove(`vt-${kind}`);
  }
}

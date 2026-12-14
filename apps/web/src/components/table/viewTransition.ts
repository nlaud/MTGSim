import { flushSync } from 'react-dom';

export type TableTransitionKind = 'pov';

interface TransitionHooks {
  before?: () => void;
  after?: () => void;
  cleanup?: () => void;
}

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
  } finally {
    hooks.cleanup?.();
    root.classList.remove(`vt-${kind}`);
  }
}

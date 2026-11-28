import {
  getAudioContext,
  resumeAudioContext,
  synthesizeSound,
  type SoundKind,
  type SoundParams,
} from './audio';

const STORAGE_KEY = 'mtgsim:muted';

/** Read muted preference from localStorage, wrapped in try/catch. Default: false (sound is on). */
export function loadMutedPreference(): boolean {
  try {
    const item = localStorage.getItem(STORAGE_KEY);
    if (item !== null) {
      return item === 'true';
    }
  } catch {
    // Ignore localStorage errors
  }
  return false;
}

/** Save muted preference to localStorage, wrapped in try/catch. */
export function saveMutedPreference(muted: boolean): void {
  try {
    localStorage.setItem(STORAGE_KEY, String(muted));
  } catch {
    // Ignore localStorage errors
  }
}

let isMuted = loadMutedPreference();
const muteListeners = new Set<(muted: boolean) => void>();

/** Returns whether sound is currently muted. */
export function getMuted(): boolean {
  return isMuted;
}

/** Sets whether sound is muted and updates localStorage and subscribers. */
export function setMuted(muted: boolean): void {
  if (isMuted === muted) return;
  isMuted = muted;
  saveMutedPreference(muted);
  for (const listener of muteListeners) {
    listener(isMuted);
  }
}

/** Toggles muted state and returns the new muted state. */
export function toggleMuted(): boolean {
  setMuted(!isMuted);
  return isMuted;
}

/** Subscribes to mute state changes. Returns an unsubscribe function. */
export function subscribeMute(listener: (muted: boolean) => void): () => void {
  muteListeners.add(listener);
  return () => {
    muteListeners.delete(listener);
  };
}

/** Plays a sound if not muted. */
export function playSound(kind: SoundKind): SoundParams | null {
  if (isMuted) return null;
  const ctx = getAudioContext();
  if (!ctx) return null;
  if (ctx.state === 'suspended') {
    void ctx.resume().catch(() => undefined);
  }
  return synthesizeSound(ctx, kind);
}

/** Target selectors for interactive click sounds. */
export const INTERACTIVE_SELECTOR = [
  'button',
  '[role="button"]',
  'a[href]',
  '[role="link"]',
  '[role="menuitem"]',
  '[role="option"]',
  '.menu-item',
  '.bf-tile',
  '.hand-card',
  '.tile',
  '.stk',
  '[data-sound="confirm"]',
].join(', ');

/** Returns whether an element is disabled. */
export function isElementDisabled(el: Element): boolean {
  if (el.matches(':disabled') || (el as HTMLButtonElement).disabled) {
    return true;
  }
  if (el.getAttribute('aria-disabled') === 'true') {
    return true;
  }
  if (el.closest('[disabled], [aria-disabled="true"]')) {
    return true;
  }
  return false;
}

/** Returns whether an element corresponds to a confirm action. */
export function isConfirmElement(el: Element): boolean {
  return el.closest('[data-sound="confirm"], [data-space-primary]') !== null;
}

/** Click handler to play confirm or click sound. */
export function handleClick(e: MouseEvent): void {
  const target = e.target as Element | null;
  if (!target) return;
  const interactive = target.closest(INTERACTIVE_SELECTOR);
  if (!interactive || isElementDisabled(interactive)) {
    return;
  }
  if (isConfirmElement(interactive)) {
    playSound('confirm');
  } else {
    playSound('click');
  }
}

/** Resumes the AudioContext on first user gesture. */
export function handleUserGesture(): void {
  resumeAudioContext();
}

/** Resets sound manager state, for unit tests. */
export function resetSoundManagerStateForTesting(): void {
  isMuted = false;
  muteListeners.clear();
}

/**
 * Initializes delegated event listeners on the document.
 * Returns a cleanup function.
 */
export function initSoundListeners(): () => void {
  const hasPointer = 'PointerEvent' in window;
  const downEvent = hasPointer ? 'pointerdown' : 'mousedown';

  document.addEventListener('click', handleClick, true);
  document.addEventListener(downEvent, handleUserGesture, { passive: true });
  document.addEventListener('keydown', handleUserGesture, { passive: true });

  return () => {
    document.removeEventListener('click', handleClick, true);
    document.removeEventListener(downEvent, handleUserGesture);
    document.removeEventListener('keydown', handleUserGesture);
  };
}

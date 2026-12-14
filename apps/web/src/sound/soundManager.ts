import {
  getAudioContext,
  resumeAudioContext,
  synthesizeSound,
  type SoundKind,
  type SoundParams,
} from './audio';

const STORAGE_KEY = 'mtgsim:muted';

export function loadMutedPreference(): boolean {
  try {
    const item = localStorage.getItem(STORAGE_KEY);
    if (item !== null) {
      return item === 'true';
    }
  } catch {}
  return false;
}

export function saveMutedPreference(muted: boolean): void {
  try {
    localStorage.setItem(STORAGE_KEY, String(muted));
  } catch {}
}

let isMuted = loadMutedPreference();
const muteListeners = new Set<(muted: boolean) => void>();

export function getMuted(): boolean {
  return isMuted;
}

export function setMuted(muted: boolean): void {
  if (isMuted === muted) return;
  isMuted = muted;
  saveMutedPreference(muted);
  for (const listener of muteListeners) {
    listener(isMuted);
  }
}

export function toggleMuted(): boolean {
  setMuted(!isMuted);
  return isMuted;
}

export function subscribeMute(listener: (muted: boolean) => void): () => void {
  muteListeners.add(listener);
  return () => {
    muteListeners.delete(listener);
  };
}

export function playSound(kind: SoundKind): SoundParams | null {
  if (isMuted) return null;
  const ctx = getAudioContext();
  if (!ctx) return null;
  if (ctx.state === 'suspended') {
    void ctx.resume().catch(() => undefined);
  }
  return synthesizeSound(ctx, kind);
}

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

export function isConfirmElement(el: Element): boolean {
  return el.closest('[data-sound="confirm"], [data-space-primary]') !== null;
}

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

export function handleUserGesture(): void {
  resumeAudioContext();
}

export function resetSoundManagerStateForTesting(): void {
  isMuted = false;
  muteListeners.clear();
}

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

import { useEffect } from 'react';

export const SPACE_PRIMARY = 'data-space-primary';

const TYPING = 'textarea, select, [contenteditable="true"], input:not([inputmode="numeric"])';

const CONTROL = 'button, [role="button"], a[href], summary, input';

export function useSpaceConfirms(): void {
  useEffect(() => {
    // Chromium reports a clicked element as focus-visible as soon as a key goes down, so the
    // last Tab and the last pointer press are tracked here.
    let tabbed = false;
    const root = document.documentElement;
    const setTabbed = (value: boolean) => {
      tabbed = value;
      root.dataset.input = value ? 'keyboard' : 'pointer';
    };
    setTabbed(false);

    const onPointer = () => {
      setTabbed(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Tab') {
        setTabbed(true);
        return;
      }
      if (e.code !== 'Space' || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return;
      const target = e.target instanceof HTMLElement ? e.target : null;
      if (target?.matches(TYPING)) return;
      const control = target?.closest(CONTROL) ?? null;
      if (tabbed && control) return;

      const modal = document.querySelector('[role="dialog"][aria-modal="true"]');
      const scope: ParentNode = modal ?? document;
      const button = [...scope.querySelectorAll<HTMLButtonElement>(`[${SPACE_PRIMARY}]`)].find(
        (b) => !b.disabled,
      );
      e.preventDefault();
      e.stopPropagation();
      if (button && !e.repeat) button.click();
    };
    // A clicked button presses on keyup of Space, so that is held back as well.
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code !== 'Space' || tabbed) return;
      const target = e.target instanceof HTMLElement ? e.target : null;
      if (target?.matches(TYPING)) return;
      e.preventDefault();
    };

    window.addEventListener('pointerdown', onPointer, true);
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('keyup', onKeyUp, true);
    return () => {
      window.removeEventListener('pointerdown', onPointer, true);
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('keyup', onKeyUp, true);
      delete root.dataset.input;
    };
  }, []);
}

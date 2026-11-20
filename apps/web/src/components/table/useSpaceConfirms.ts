import { useEffect } from 'react';

/** Marks the button that Space presses. A dialog's mark wins over the table's. */
export const SPACE_PRIMARY = 'data-space-primary';

/** Fields where Space types a space. Number fields are left out: Space confirms them. */
const TYPING = 'textarea, select, [contenteditable="true"], input:not([inputmode="numeric"])';

/** Controls that Space presses natively when the player reaches them with Tab. */
const CONTROL = 'button, [role="button"], a[href], summary, input';

/**
 * Space presses the main button of whatever is open: the confirm button of a dialog, or on
 * the table Keep, Confirm, Auto pay, Pass priority, or the attack and block buttons.
 *
 * Focus left behind by a click never takes Space away: a clicked card, tile or button is not
 * pressed again. Only a control the player moved to with Tab keeps Space for itself, as
 * keyboard users expect. Browsers cannot tell the two apart reliably (Chromium reports a
 * clicked element as focus-visible as soon as a key goes down), so the hook follows the last
 * Tab and the last pointer press itself. Space is left alone while the player types in a text
 * field.
 */
export function useSpaceConfirms(): void {
  useEffect(() => {
    // Whether focus last moved with the keyboard, not with a pointer or a script. The page
    // shows it as `data-input` on the root, so styles can follow keyboard focus only: the
    // hand opens for a card reached with Tab, not for one that keeps focus after a click.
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
      // Main buttons render only while they apply, so the first enabled one is the one.
      const button = [...scope.querySelectorAll<HTMLButtonElement>(`[${SPACE_PRIMARY}]`)].find(
        (b) => !b.disabled,
      );
      // Space never presses the clicked control again, and never scrolls the page.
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

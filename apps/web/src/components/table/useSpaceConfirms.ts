import { useEffect } from 'react';

/** Whether the element has focus from the keyboard rather than from a click. */
function focusedByKeyboard(el: Element): boolean {
  try {
    return el.matches(':focus-visible');
  } catch {
    return false;
  }
}

/** Marks the button that Space presses. A dialog's mark wins over the table's. */
export const SPACE_PRIMARY = 'data-space-primary';

/**
 * Space presses the main button of whatever is open: the confirm button of a dialog, or on
 * the table Keep, Confirm, Auto pay, Pass priority, or the attack and block buttons.
 * It leaves Space alone while the player types in a text field, and on a control the player
 * reached with the keyboard, where Space already presses that control. A mouse click that
 * leaves focus on a card or button does not take Space away.
 */
export function useSpaceConfirms(): void {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.code !== 'Space' || e.repeat || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) {
        return;
      }
      if (e.defaultPrevented) return;
      const target = e.target instanceof HTMLElement ? e.target : null;
      if (
        target?.matches(
          'textarea, select, [contenteditable="true"], input:not([inputmode="numeric"])',
        )
      ) {
        return;
      }
      if (target?.closest('button, [role="button"]') && focusedByKeyboard(target)) {
        return;
      }
      const dialog = document.querySelector('[role="dialog"]');
      const scope: ParentNode = dialog ?? document;
      // Main buttons render only while they apply, so the first enabled one is the one.
      const button = [...scope.querySelectorAll<HTMLButtonElement>(`[${SPACE_PRIMARY}]`)].find(
        (b) => !b.disabled,
      );
      if (!button) return;
      e.preventDefault();
      button.click();
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
    };
  }, []);
}

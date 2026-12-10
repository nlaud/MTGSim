import { useContext, useEffect, useRef } from 'react';
import type { ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { AbilityTextBlock } from './AbilityTextBlock';
import type { AskerText } from './askerText';
import { DialogOpenContext } from './dialogOpen';

interface TableDialogProps {
  title: string;
  /** One line under the title that says what the choice does. */
  subtitle?: string;
  /** The spell or ability that asks, with its rules text, shown under the subtitle. */
  ability?: AskerText | undefined;
  className?: string;
  /** Lets clicks reach the table behind the dialog, for a choice that needs the board too. */
  passThrough?: boolean;
  /**
   * Closes the dialog on Escape and on a click outside it.
   * Leave it out for a choice that the game waits for.
   */
  onCancel?: (() => void) | undefined;
  children: ReactNode;
}

const FOCUSABLE = 'button:not(:disabled), input:not(:disabled), select:not(:disabled)';
const TEXT_FIELD = 'input:not([type="checkbox"]):not([type="radio"]):not(:disabled)';

/**
 * A small window over the table, for a choice that needs more than a click on a card.
 * It uses the same window style as the decklist editor.
 */
export function TableDialog({
  title,
  subtitle,
  ability,
  className,
  passThrough = false,
  onCancel,
  children,
}: TableDialogProps) {
  const panelRef = useRef<HTMLDivElement>(null);
  const pressedOutsideRef = useRef(false);
  const onOpen = useContext(DialogOpenContext);

  useEffect(() => {
    onOpen();
  }, [onOpen]);

  // Focus goes to the control marked data-autofocus, else to the first field to type in, else
  // to the window itself. A choice among cards or options never starts on its first one:
  // after a key such as Space the browser would draw the keyboard focus ring on it, though
  // nothing is picked yet. Tab goes into the window from there.
  useEffect(() => {
    const panel = panelRef.current;
    (
      panel?.querySelector<HTMLElement>('[data-autofocus]') ??
      panel?.querySelector<HTMLElement>(TEXT_FIELD) ??
      panel
    )?.focus();
  }, []);

  return createPortal(
    <div
      className={passThrough ? 'modal-backdrop pass-through' : 'modal-backdrop'}
      onMouseDown={(e) => {
        pressedOutsideRef.current = e.target === e.currentTarget;
      }}
      onClick={(e) => {
        if (pressedOutsideRef.current && e.target === e.currentTarget) onCancel?.();
      }}
    >
      <div
        ref={panelRef}
        className={className ? `modal table-dialog ${className}` : 'modal table-dialog'}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        tabIndex={-1}
        onKeyDown={(e) => {
          if (e.key === 'Escape' && onCancel) {
            e.preventDefault();
            onCancel();
            return;
          }
          // Keep keyboard focus inside the window.
          if (e.key === 'Tab' && panelRef.current) {
            const focusable = [...panelRef.current.querySelectorAll<HTMLElement>(FOCUSABLE)];
            const first = focusable[0];
            const last = focusable[focusable.length - 1];
            const onPanel = document.activeElement === panelRef.current;
            if (e.shiftKey && (onPanel || document.activeElement === first)) {
              e.preventDefault();
              last?.focus();
            } else if (!e.shiftKey && document.activeElement === last) {
              e.preventDefault();
              first?.focus();
            }
          }
        }}
      >
        <div className="modal-head">
          <h3>{title}</h3>
        </div>
        {subtitle && <p className="table-dialog-sub">{subtitle}</p>}
        {ability && <AbilityTextBlock asker={ability} />}
        {children}
      </div>
    </div>,
    document.body,
  );
}

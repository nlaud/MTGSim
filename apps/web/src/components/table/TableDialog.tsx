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

  useEffect(() => {
    const panel = panelRef.current;
    const first =
      panel?.querySelector<HTMLElement>('[data-autofocus]') ??
      panel?.querySelector<HTMLElement>(FOCUSABLE);
    first?.focus();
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
            if (e.shiftKey && document.activeElement === first) {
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

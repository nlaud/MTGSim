import { useContext, useEffect, useRef } from 'react';
import type { ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { AbilityTextBlock } from './AbilityTextBlock';
import type { AskerText } from './askerText';
import { useBackdropClickToClose } from '../../hooks/useBackdropClickToClose';
import { CloseZoomOnDialogContext } from './closeZoomOnDialog';

interface TableDialogProps {
  title: string;
  subtitle?: string;
  ability?: AskerText | undefined;
  className?: string;
  passThrough?: boolean;
  onCancel?: (() => void) | undefined;
  children: ReactNode;
}

const FOCUSABLE = ['button', 'input', 'select']
  .map((tag) => `${tag}:not(:disabled):not([tabindex="-1"])`)
  .join(', ');
const TEXT_FIELD = 'input:not([type="checkbox"]):not([type="radio"]):not(:disabled)';

function initialFocusTarget(panel: HTMLElement): HTMLElement {
  return (
    panel.querySelector<HTMLElement>('[data-autofocus]:not(:disabled)') ??
    panel.querySelector<HTMLElement>(TEXT_FIELD) ??
    panel
  );
}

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
  const backdropClick = useBackdropClickToClose(onCancel);
  const closeZoom = useContext(CloseZoomOnDialogContext);

  useEffect(() => {
    closeZoom();
  }, [closeZoom]);

  useEffect(() => {
    const panel = panelRef.current;
    if (panel) {
      initialFocusTarget(panel).focus();
    }
  }, []);

  useEffect(() => {
    if (!onCancel) return undefined;
    const onKeyDown = (e: KeyboardEvent) => {
      const panel = panelRef.current;
      if (e.key !== 'Escape' || e.defaultPrevented || !panel) return;
      if (document.activeElement?.closest('[role="dialog"]')) return;
      const dialogs = document.querySelectorAll('[role="dialog"]');
      if (dialogs[dialogs.length - 1] !== panel) return;
      e.preventDefault();
      onCancel();
    };
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('keydown', onKeyDown);
    };
  }, [onCancel]);

  return createPortal(
    <div
      className={passThrough ? 'modal-backdrop pass-through' : 'modal-backdrop'}
      {...backdropClick}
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
            e.stopPropagation();
            onCancel();
            return;
          }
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

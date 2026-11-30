import { useEffect, useRef, useState } from 'react';
import type { KeyboardEvent } from 'react';
import { createPortal } from 'react-dom';

interface SeatMenuProps {
  seatName: string;
  /** Whether the seat has a commander, which shows the command zone toggle. */
  hasCommander: boolean;
  alwaysMoveToCommandZone: boolean;
  onToggleAlwaysMove: () => void;
  onConcede: () => void;
}

/**
 * The menu of the seat on view: the commander setting of the seat and Concede. It opens from a
 * button in the seat header, and the arrow keys, Home, End and Escape work as in any menu.
 */
export function SeatMenu({
  seatName,
  hasCommander,
  alwaysMoveToCommandZone,
  onToggleAlwaysMove,
  onConcede,
}: SeatMenuProps) {
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState({ left: 0, bottom: 0 });
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  const items = () =>
    menuRef.current ? [...menuRef.current.querySelectorAll<HTMLElement>('[role^="menuitem"]')] : [];

  const close = (restoreFocus: boolean) => {
    setOpen(false);
    if (restoreFocus) buttonRef.current?.focus();
  };

  useEffect(() => {
    if (!open) return undefined;
    items()[0]?.focus();
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target instanceof Node ? e.target : null;
      if (target && (menuRef.current?.contains(target) || buttonRef.current?.contains(target))) {
        return;
      }
      setOpen(false);
    };
    window.addEventListener('mousedown', onPointerDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
    };
  }, [open]);

  const toggle = () => {
    if (!open && buttonRef.current) {
      const rect = buttonRef.current.getBoundingClientRect();
      // The menu opens above the button, kept inside the window.
      setPos({
        left: Math.max(8, Math.min(rect.left, window.innerWidth - 300)),
        bottom: window.innerHeight - rect.top + 6,
      });
    }
    setOpen((o) => !o);
  };

  const onMenuKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const list = items();
    const index = list.findIndex((el) => el === document.activeElement);
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close(true);
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      list[(index + 1) % list.length]?.focus();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      list[(index - 1 + list.length) % list.length]?.focus();
    } else if (e.key === 'Home') {
      e.preventDefault();
      list[0]?.focus();
    } else if (e.key === 'End') {
      e.preventDefault();
      list[list.length - 1]?.focus();
    } else if (e.key === 'Tab') {
      setOpen(false);
    }
  };

  return (
    <>
      <button
        ref={buttonRef}
        type="button"
        className="seat-menu-btn"
        aria-label={`Menu for ${seatName}`}
        aria-haspopup="menu"
        aria-expanded={open}
        title="Seat menu"
        onClick={toggle}
      >
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" focusable="false">
          <circle cx="3" cy="8" r="1.4" fill="currentColor" />
          <circle cx="8" cy="8" r="1.4" fill="currentColor" />
          <circle cx="13" cy="8" r="1.4" fill="currentColor" />
        </svg>
      </button>
      {open &&
        createPortal(
          <div
            ref={menuRef}
            className="seat-menu"
            role="menu"
            aria-label={`${seatName} menu`}
            style={{ left: `${pos.left.toString()}px`, bottom: `${pos.bottom.toString()}px` }}
            onKeyDown={onMenuKeyDown}
          >
            {hasCommander && (
              <button
                type="button"
                role="menuitemcheckbox"
                aria-checked={alwaysMoveToCommandZone}
                className="seat-menu-item"
                onClick={onToggleAlwaysMove}
              >
                <span className={alwaysMoveToCommandZone ? 'check on' : 'check'} aria-hidden="true">
                  {alwaysMoveToCommandZone ? '✓' : ''}
                </span>
                Always move it to the command zone
              </button>
            )}
            <button
              type="button"
              role="menuitem"
              className="seat-menu-item danger"
              onClick={() => {
                close(false);
                onConcede();
              }}
            >
              <span className="check" aria-hidden="true" />
              Concede
            </button>
          </div>,
          document.body,
        )}
    </>
  );
}

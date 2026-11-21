import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';

interface DecklistEditorProps {
  deckName: string;
  text: string;
  /** The number of problems in the latest report, shown while the user types. */
  problemCount: number;
  /** A 1-based decklist line to select when the editor opens. */
  selectLine: number | null;
  onChange: (text: string) => void;
  /** Called when the editor closes: by the Save button, Escape or a click outside the window. */
  onClose: () => void;
}

/** The start and end offsets of a 1-based line in the text. */
function lineRange(text: string, line: number): [number, number] {
  const lines = text.split('\n');
  let start = 0;
  for (let i = 0; i < line - 1 && i < lines.length; i++) {
    start += (lines[i]?.length ?? 0) + 1;
  }
  return [start, start + (lines[line - 1]?.length ?? 0)];
}

/**
 * A window in the middle of the screen to edit the decklist.
 * Every way of closing it saves, so the parent saves in `onClose`.
 */
export function DecklistEditor({
  deckName,
  text,
  problemCount,
  selectLine,
  onChange,
  onClose,
}: DecklistEditorProps) {
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const saveRef = useRef<HTMLButtonElement | null>(null);
  // A click closes the window only when it both starts and ends outside it, so that a text
  // selection that ends outside the window does not close it.
  const pressedOutsideRef = useRef(false);
  // The text and line at the moment the editor opened.
  const [opening] = useState(() => ({ text, selectLine }));

  useEffect(() => {
    const textarea = textareaRef.current;
    if (!textarea) {
      return;
    }
    textarea.focus();
    if (opening.selectLine !== null) {
      const [start, end] = lineRange(opening.text, opening.selectLine);
      textarea.setSelectionRange(start, end);
      // Scroll the selected line into view.
      const lineHeight = parseFloat(getComputedStyle(textarea).lineHeight) || 18;
      textarea.scrollTop = Math.max(0, (opening.selectLine - 3) * lineHeight);
    } else {
      textarea.setSelectionRange(textarea.value.length, textarea.value.length);
    }
  }, [opening]);

  return createPortal(
    <div
      className="modal-backdrop"
      onMouseDown={(e) => {
        pressedOutsideRef.current = e.target === e.currentTarget;
      }}
      onClick={(e) => {
        if (pressedOutsideRef.current && e.target === e.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="decklist-editor-title"
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            e.preventDefault();
            onClose();
            return;
          }
          // Keep keyboard focus inside the window.
          if (e.key === 'Tab') {
            const focusable = [textareaRef.current, saveRef.current].filter(
              (el): el is HTMLTextAreaElement | HTMLButtonElement => el !== null,
            );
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
          <h3 id="decklist-editor-title">Edit decklist</h3>
          <span className="modal-sub">{deckName}</span>
        </div>
        <textarea
          ref={textareaRef}
          className="modal-textarea"
          value={text}
          onChange={(e) => {
            onChange(e.target.value);
          }}
          placeholder={'4 Card name\nSideboard\n2 Card name'}
          aria-label="Decklist input"
          spellCheck={false}
        />
        <div className="modal-foot">
          <span className="modal-hint">
            {problemCount > 0 &&
              `${problemCount.toString()} ${problemCount === 1 ? 'problem' : 'problems'}`}
          </span>
          <button
            ref={saveRef}
            type="button"
            className="btn2 pri"
            data-sound="confirm"
            onClick={onClose}
          >
            Save
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}

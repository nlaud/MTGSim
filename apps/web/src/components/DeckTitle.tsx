import { useRef, useState, type ReactNode } from 'react';
import { EditIcon } from './Icons';

interface DeckTitleProps {
  name: string;
  /** Called with the new name when the user commits a rename that changes it. */
  onRename: (name: string) => void;
  /** Shown at the right of the title. The text box takes its place while the user renames. */
  aside?: ReactNode;
}

/**
 * The deck name as a title. A click turns it into a text box.
 * Enter or a click elsewhere keeps the new name, and Escape cancels.
 */
export function DeckTitle({ name, onRename, aside }: DeckTitleProps) {
  // The name being typed, or null when the title is not being edited.
  const [draft, setDraft] = useState<string | null>(null);
  const cancelledRef = useRef(false);

  const commit = () => {
    if (draft === null) {
      return;
    }
    const next = draft.trim();
    setDraft(null);
    if (!cancelledRef.current && next !== '' && next !== name) {
      onRename(next);
    }
  };

  if (draft !== null) {
    return (
      <div className="deck-title-area">
        <input
          type="text"
          className="deck-title-input"
          value={draft}
          maxLength={100}
          aria-label="Deck name"
          autoFocus
          onFocus={(e) => {
            e.currentTarget.select();
          }}
          onChange={(e) => {
            setDraft(e.target.value);
          }}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.currentTarget.blur();
            } else if (e.key === 'Escape') {
              cancelledRef.current = true;
              e.currentTarget.blur();
            }
          }}
        />
      </div>
    );
  }

  return (
    <div className="deck-title-area">
      <h2 className="deck-title">
        <button
          type="button"
          className="deck-title-btn"
          title="Rename deck"
          onClick={() => {
            cancelledRef.current = false;
            setDraft(name);
          }}
        >
          <span className="deck-title-text">{name}</span>
          <span className="deck-title-pencil">
            <EditIcon />
          </span>
        </button>
      </h2>
      {aside}
    </div>
  );
}

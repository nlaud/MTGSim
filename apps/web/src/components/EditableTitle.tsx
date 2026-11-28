import { useRef, useState } from 'react';
import { EditIcon } from './Icons';

interface EditableTitleProps {
  name: string;
  /** The name of the text box, such as "Deck name". */
  label: string;
  /** The tooltip of the title, such as "Rename deck". */
  hint: string;
  /** Called with the new name when the user commits a rename that changes it. */
  onRename: (name: string) => void;
  maxLength?: number;
}

/**
 * A name as a title. A click turns it into a text box.
 * Enter or a click elsewhere keeps the new name, and Escape cancels.
 */
export function EditableTitle({
  name,
  label,
  hint,
  onRename,
  maxLength = 100,
}: EditableTitleProps) {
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
      <input
        type="text"
        className="title-edit-input"
        value={draft}
        maxLength={maxLength}
        aria-label={label}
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
    );
  }

  return (
    <h2 className="title-edit">
      <button
        type="button"
        className="title-edit-btn"
        title={hint}
        onClick={() => {
          cancelledRef.current = false;
          setDraft(name);
        }}
      >
        <span className="title-edit-text">{name}</span>
        <EditIcon />
      </button>
    </h2>
  );
}

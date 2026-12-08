import type { ReactNode } from 'react';

interface CardFaceProps {
  name: string;
  imageUrl?: string | null | undefined;
}

/** A card as a picture, or its name on a blank card when there is no picture. */
export function CardFace({ name, imageUrl }: CardFaceProps) {
  return imageUrl ? (
    <img src={imageUrl} alt="" className="card-choice-img" draggable={false} />
  ) : (
    <span className="card-choice-blank" aria-hidden="true">
      {name}
    </span>
  );
}

interface CardChoiceProps extends CardFaceProps {
  selected?: boolean;
  /** How the choice is announced: one of many, any number, or a plain button. */
  role?: 'radio' | 'checkbox' | undefined;
  /** What a selected card shows in its corner. */
  mark?: string;
  /** More text under the name, such as whose graveyard the card is in. */
  detail?: ReactNode;
  /** The spoken name, when it says more than the text of the card. */
  label?: string | undefined;
  autoFocus?: boolean;
  onClick: () => void;
  onDoubleClick?: (() => void) | undefined;
}

/**
 * A card to click in a dialog, shown as its picture with its name below. It is for cards that
 * have no tile on the table, such as cards in a graveyard, a library or a sideboard.
 */
export function CardChoice({
  name,
  imageUrl,
  selected = false,
  role,
  mark = '✓',
  detail,
  label,
  autoFocus = false,
  onClick,
  onDoubleClick,
}: CardChoiceProps) {
  return (
    <button
      type="button"
      className={selected ? 'card-choice selected' : 'card-choice'}
      role={role}
      aria-checked={role ? selected : undefined}
      aria-pressed={role ? undefined : selected}
      aria-label={label}
      data-autofocus={autoFocus ? '' : undefined}
      onClick={onClick}
      onDoubleClick={onDoubleClick}
    >
      <span className="card-choice-face">
        <CardFace name={name} imageUrl={imageUrl} />
        {selected && (
          <span className="pick-badge" aria-hidden="true">
            {mark}
          </span>
        )}
      </span>
      <span className="card-choice-name">
        {name}
        {detail}
      </span>
    </button>
  );
}

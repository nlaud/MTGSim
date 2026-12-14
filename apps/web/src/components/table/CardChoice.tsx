import type { ReactNode } from 'react';

interface CardFaceProps {
  name: string;
  imageUrl?: string | null | undefined;
}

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
  role?: 'radio' | 'checkbox' | undefined;
  mark?: string;
  detail?: ReactNode;
  label?: string | undefined;
  onClick: () => void;
  onDoubleClick?: (() => void) | undefined;
}

export function CardChoice({
  name,
  imageUrl,
  selected = false,
  role,
  mark = '✓',
  detail,
  label,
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

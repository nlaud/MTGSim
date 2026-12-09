import { useState } from 'react';
import type { KeyboardEvent } from 'react';
import type { CardAction } from './cardActions';

interface CardActionListProps {
  actions: readonly CardAction[];
  /** Leaves the focus to another field of the dialog, such as the number of a pile. */
  noAutofocus?: boolean;
  onChoose: (action: CardAction, timeStamp: number) => void;
}

/** The kinds of action that need a label next to their cost. */
const UNLABELED = new Set(['Loyalty', 'Activated']);

/**
 * The things a card can do, one row each with its cost and its text. A click on a row does it.
 * A row that cannot be used now says why.
 */
export function CardActionList({ actions, noAutofocus = false, onChoose }: CardActionListProps) {
  const first = actions.find((a) => a.isLegal) ?? actions[0];
  const [selectedKey, setSelectedKey] = useState(first?.key ?? null);

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const rows = [...e.currentTarget.querySelectorAll<HTMLElement>('.ability-item.legal')];
      const at = rows.indexOf(document.activeElement as HTMLElement);
      const next = rows[(at + (e.key === 'ArrowDown' ? 1 : rows.length - 1)) % rows.length];
      if (next) {
        e.preventDefault();
        next.focus();
      }
    }
  };

  return (
    <div className="ability-list" role="list" onKeyDown={handleKeyDown}>
      {actions.map((action) => (
        <button
          key={action.key}
          type="button"
          className={`ability-item ${action.isLegal ? 'legal' : 'disabled'} ${selectedKey === action.key ? 'selected' : ''}`}
          disabled={!action.isLegal}
          data-autofocus={action === first && !noAutofocus ? '' : undefined}
          data-space-primary={action === first ? '' : undefined}
          data-sound="confirm"
          aria-label={`${UNLABELED.has(action.kindLabel) ? '' : `${action.kindLabel} `}ability: ${action.costText}: ${action.effectText}${action.disabledReason ? ` (${action.disabledReason})` : ''}`}
          onFocus={() => {
            setSelectedKey(action.key);
          }}
          onClick={(e) => {
            onChoose(action, e.timeStamp);
          }}
        >
          <span className="ability-head">
            <span className="ability-cost">{action.costText}</span>
            {!UNLABELED.has(action.kindLabel) && (
              <span className={`ability-badge badge-${action.kindLabel.toLowerCase()}`}>
                {action.kindLabel}
              </span>
            )}
          </span>
          <span className="ability-effect">{action.effectText}</span>
          {action.disabledReason && (
            <span className="ability-disabled-reason">{action.disabledReason}</span>
          )}
        </button>
      ))}
    </div>
  );
}

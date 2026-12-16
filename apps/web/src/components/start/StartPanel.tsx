import { useId, useState } from 'react';
import type { ReactNode } from 'react';
import { Link } from 'react-router-dom';
import { Spinner } from '../CardImage';
import './startFlow.css';

interface StartPanelProps {
  children: ReactNode;
  more: ReactNode;
  beforeStart?: ReactNode;
  startLabel: string;
  startingLabel: string;
  starting: boolean;
  canStart: boolean;
  onStart: () => void;
}

export function StartPanel({
  children,
  more,
  beforeStart,
  startLabel,
  startingLabel,
  starting,
  canStart,
  onStart,
}: StartPanelProps) {
  const [moreOpen, setMoreOpen] = useState(false);
  const moreId = useId();
  return (
    <form
      className="start-panel"
      onSubmit={(e) => {
        e.preventDefault();
        onStart();
      }}
    >
      {children}
      {moreOpen && (
        <div id={moreId} className="start-more">
          {more}
        </div>
      )}
      <div className="start-foot">
        <button
          type="button"
          className={moreOpen ? 'start-more-toggle open' : 'start-more-toggle'}
          aria-expanded={moreOpen}
          aria-controls={moreId}
          onClick={() => {
            setMoreOpen((open) => !open);
          }}
        >
          More
          <svg viewBox="0 0 10 6" aria-hidden="true">
            <path d="M1 1l4 4 4-4" />
          </svg>
        </button>
        {beforeStart}
        <button
          type="submit"
          className="btn-start-game"
          data-sound="confirm"
          disabled={!canStart || starting}
        >
          {starting ? (
            <>
              <Spinner />
              {startingLabel}
            </>
          ) : (
            startLabel
          )}
        </button>
      </div>
    </form>
  );
}

export function NoDecks() {
  return (
    <p className="start-empty">
      No saved decks. <Link to="/decks">Create one</Link>
    </p>
  );
}

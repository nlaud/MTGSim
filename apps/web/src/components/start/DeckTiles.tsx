import { useRef, useState } from 'react';
import type { ReactNode } from 'react';
import type { DeckSummary } from '../../generated/DeckSummary';
import { DeckPicker } from './DeckPicker';
import { DeckFace } from './DeckFace';
import { deckLabel } from './deckChoices';
import type { DeckEntry } from './deckChoices';
import './startFlow.css';

interface DeckTilesProps {
  decks: DeckSummary[];
  entries: DeckEntry[];
  maxDecks: number;
  onAdd: (slug: string) => void;
  onSwap: (id: number, slug: string) => void;
  onRemove: (id: number) => void;
  renderExtra?: (entry: DeckEntry, label: string) => ReactNode;
}

type Picking = { kind: 'add' } | { kind: 'swap'; id: number };

export function DeckTiles({
  decks,
  entries,
  maxDecks,
  onAdd,
  onSwap,
  onRemove,
  renderExtra,
}: DeckTilesProps) {
  const [picking, setPicking] = useState<Picking | null>(null);
  const opener = useRef<Element | null>(null);

  const open = (next: Picking) => {
    opener.current = document.activeElement;
    setPicking(next);
  };
  const close = () => {
    setPicking(null);
    const target = opener.current;
    if (target instanceof HTMLElement && target.isConnected) target.focus();
  };

  const swapping = picking?.kind === 'swap' ? entries.find((e) => e.id === picking.id) : undefined;

  return (
    <>
      <div className="deck-tiles" role="group" aria-label="Decks">
        {entries.map((entry, index) => {
          const deck = decks.find((d) => d.slug === entry.slug);
          const label = deckLabel(deck, entries, index);
          return (
            <div key={entry.id} className="deck-tile">
              <button
                type="button"
                className="deck-tile-main"
                aria-label={`Change ${label}`}
                onClick={() => {
                  open({ kind: 'swap', id: entry.id });
                }}
              >
                {deck && <DeckFace deck={deck} />}
                <span className="deck-name">{deck?.name ?? entry.slug}</span>
              </button>
              <button
                type="button"
                className="deck-tile-remove"
                aria-label={`Remove ${label}`}
                onClick={() => {
                  onRemove(entry.id);
                }}
              >
                <svg viewBox="0 0 12 12" aria-hidden="true">
                  <path d="M2.5 2.5l7 7M9.5 2.5l-7 7" />
                </svg>
              </button>
              {renderExtra?.(entry, label)}
            </div>
          );
        })}
        {entries.length < maxDecks && (
          <button
            type="button"
            className="deck-tile-add"
            aria-label="Add a deck"
            title="Add a deck"
            onClick={() => {
              open({ kind: 'add' });
            }}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <path d="M8 2.5v11M2.5 8h11" />
            </svg>
          </button>
        )}
      </div>
      {picking && (
        <DeckPicker
          decks={decks}
          current={swapping?.slug ?? null}
          onClose={close}
          onPick={(slug) => {
            if (picking.kind === 'add') onAdd(slug);
            else onSwap(picking.id, slug);
            close();
          }}
        />
      )}
    </>
  );
}

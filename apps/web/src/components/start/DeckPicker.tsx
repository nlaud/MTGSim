import { FORMAT_LABELS } from '../../formats';
import type { DeckSummary } from '../../generated/DeckSummary';
import { TableDialog } from '../table/TableDialog';
import { decksByFormat } from './deckChoices';
import { DeckFace } from './DeckFace';
import './startFlow.css';

interface DeckPickerProps {
  decks: DeckSummary[];
  current: string | null;
  onPick: (slug: string) => void;
  onClose: () => void;
}

export function DeckPicker({ decks, current, onPick, onClose }: DeckPickerProps) {
  const groups = decksByFormat(decks);
  const focused = decks.some((deck) => deck.slug === current) ? current : groups[0]?.decks[0]?.slug;
  return (
    <TableDialog title="Choose a deck" className="deck-picker" onCancel={onClose}>
      <div className="deck-picker-body">
        {groups.map((group) => (
          <section
            key={group.format}
            className="deck-picker-group"
            aria-label={FORMAT_LABELS[group.format]}
          >
            <h4 className="deck-picker-format">{FORMAT_LABELS[group.format]}</h4>
            <div className="deck-picker-grid">
              {group.decks.map((deck) => (
                <button
                  key={deck.slug}
                  type="button"
                  className="deck-choice"
                  aria-label={deck.name}
                  aria-current={deck.slug === current ? 'true' : undefined}
                  data-autofocus={deck.slug === focused ? '' : undefined}
                  onClick={() => {
                    onPick(deck.slug);
                  }}
                >
                  <DeckFace deck={deck} />
                  <span className="deck-name">{deck.name}</span>
                </button>
              ))}
            </div>
          </section>
        ))}
      </div>
    </TableDialog>
  );
}

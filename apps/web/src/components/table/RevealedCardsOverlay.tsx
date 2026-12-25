import type { RevealedCard } from '../../generated/RevealedCard';
import { CardFace } from './CardChoice';
import { useFreshEvents } from './useFreshEvents';

interface RevealedCardsOverlayProps {
  cards: RevealedCard[];
  playerNames: string[];
  pictureOf: (cardId: string) => string | null | undefined;
}

const SHOW_MS = 4500;

export function RevealedCardsOverlay({ cards, playerNames, pictureOf }: RevealedCardsOverlayProps) {
  const shown = useFreshEvents(cards, SHOW_MS);
  if (shown.length === 0) return null;
  return (
    <div className="revealed-cards" role="status" aria-label="Revealed cards">
      {shown.map(({ seq, seat, cardId, name }) => (
        <figure key={seq} className="revealed-card">
          <span className="revealed-card-face">
            <CardFace name={name} imageUrl={pictureOf(cardId)} />
          </span>
          <figcaption>
            {playerNames[seat] ?? `Seat ${(seat + 1).toString()}`} reveals {name}
          </figcaption>
        </figure>
      ))}
    </div>
  );
}

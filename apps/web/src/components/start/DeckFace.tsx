import { cardImageUrl } from '../../api';
import type { DeckSummary } from '../../generated/DeckSummary';
import { CardImage } from '../CardImage';

export function DeckFace({ deck }: { deck: DeckSummary }) {
  const printingId = deck.faceCard?.printingId;
  return (
    <span className="deck-face">
      {printingId ? (
        <CardImage src={cardImageUrl(printingId, 0, 'grid')} alt="" ariaHidden />
      ) : (
        <span className="deck-face-ph">{deck.faceCard?.name}</span>
      )}
    </span>
  );
}

import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { DecisionRequest } from '../../generated/DecisionRequest';

/** The picture of a card for a dialog that lists cards, or null while its details load. */
export function cardPicture(
  cardId: string | null | undefined,
  cardCache: Record<string, CardDetail>,
): string | null {
  const printing = cardId ? cardCache[cardId]?.defaultPrintingId : undefined;
  return printing ? cardImageUrl(printing, 0, 'grid') : null;
}

/** The ids of the cards a choice names itself, because no zone the player sees holds them. */
export function cardIdsOfRequest(request: DecisionRequest | null): string[] {
  switch (request?.kind) {
    case 'orderLibraryCards':
      return request.cardIds;
    case 'chooseDungeon':
      return request.options;
    case 'chooseOutsideGameCard':
      return request.cards.map((card) => card.cardId);
    case 'separatePiles':
      return request.cards.flatMap((card) => card.cardId ?? []);
    case 'choosePile':
      return request.piles.flat().flatMap((card) => card.cardId ?? []);
    default:
      return [];
  }
}

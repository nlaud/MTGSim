import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { DecisionRequest } from '../../generated/DecisionRequest';

export function cardPicture(
  cardId: string | null | undefined,
  cardCache: Record<string, CardDetail>,
): string | null {
  const printing = cardId ? cardCache[cardId]?.defaultPrintingId : undefined;
  return printing ? cardImageUrl(printing, 0, 'grid') : null;
}

export function cardIdsOfRequest(request: DecisionRequest | null): string[] {
  switch (request?.kind) {
    case 'orderLibraryCards':
      return request.cardIds;
    case 'arrangeLibraryTop':
    case 'chooseLibraryCards':
      return request.cards.map((card) => card.cardId);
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

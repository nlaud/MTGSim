import { copyTileFace, flyTileLayer } from './tileLayer';

/** How long a played card takes to fly from the hand to the battlefield. */
export const PLAY_FLIGHT_MS = 420;

/** Where a played card started, captured before the table updates. */
export interface PlayOrigin {
  /** The card face in the hand. */
  rect: DOMRect;
  /** The full card image in the hand, if it had one. */
  imageSrc: string | null;
  /** True when the seat already had a pile of this card for it to join. */
  joinsPile: boolean;
}

/** The tile a played card goes to. A card enters untapped, so it joins an untapped pile. */
function findTile(seat: number, cardId: string): HTMLElement | null {
  const tiles = document.querySelectorAll<HTMLElement>(
    `.seat[data-seat="${seat.toString()}"] .bf-tile[data-card-id="${CSS.escape(cardId)}"]`,
  );
  return [...tiles].find((tile) => !tile.classList.contains('tapped')) ?? null;
}

/**
 * Records where the clicked hand card is, before the update removes it from the hand.
 * Returns null when the card is not on screen.
 */
export function capturePlayOrigin(
  cardKey: string,
  seat: number,
  cardId: string,
): PlayOrigin | null {
  const card = document.querySelector<HTMLElement>(
    `.hand [data-card-key="${CSS.escape(cardKey)}"]`,
  );
  if (!card) {
    return null;
  }
  const face = card.querySelector<HTMLElement>('.hand-card-face') ?? card;
  const image = card.querySelector('img');
  return {
    rect: face.getBoundingClientRect(),
    imageSrc: image ? image.currentSrc || image.src : null,
    joinsPile: findTile(seat, cardId) !== null,
  };
}

/**
 * Flies a played card from where it was in the hand to its battlefield tile. The card
 * changes shape on the way and fades from the full card into the art the tile shows.
 * A pile the card joins stays where it is the whole time. A new tile stays hidden
 * until the card lands on it, so the card never shows twice. Resolves on landing.
 */
export async function flyPlayedCard(origin: PlayOrigin, seat: number, cardId: string) {
  const tile = findTile(seat, cardId);
  const face = tile?.querySelector<HTMLElement>('.face');
  if (!tile || !face) {
    return;
  }
  const to = face.getBoundingClientRect();
  const from = origin.rect;

  const flying = document.createElement('div');
  flying.className = 'flying-card flying-play';
  flying.setAttribute('aria-hidden', 'true');
  const layer = (src: string, className: string) => {
    const img = document.createElement('img');
    img.src = src;
    img.alt = '';
    img.className = className;
    flying.appendChild(img);
    return img;
  };
  const full = origin.imageSrc ? layer(origin.imageSrc, 'flying-full') : null;
  // The tile, with its name and power and toughness, shows under the full card from the
  // start, so nothing of it appears only on landing.
  const tileFace = copyTileFace(tile);
  document.body.appendChild(flying);

  if (!origin.joinsPile) {
    tile.style.visibility = 'hidden';
  }
  const timing = {
    duration: PLAY_FLIGHT_MS,
    easing: 'cubic-bezier(0.2, 0.7, 0.2, 1)',
    fill: 'both' as const,
  };
  const box = (r: DOMRect) => ({
    left: `${r.left.toString()}px`,
    top: `${r.top.toString()}px`,
    width: `${r.width.toString()}px`,
    height: `${r.height.toString()}px`,
  });
  try {
    await Promise.all([
      flying.animate([box(from), box(to)], timing).finished,
      tileFace ? flyTileLayer(flying, tileFace, from, to, timing, true).finished : undefined,
      full?.animate([{ opacity: 1 }, { opacity: 1, offset: 0.3 }, { opacity: 0 }], timing).finished,
    ]);
  } finally {
    flying.remove();
    tile.style.visibility = '';
  }
}

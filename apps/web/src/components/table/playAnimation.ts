import { copyTileFace, flyTileLayer } from './tileLayer';

/** How long a played card takes to fly from the hand to the battlefield. */
export const PLAY_FLIGHT_MS = 420;

/** Where a played card started, captured before the table updates. */
export interface PlayOrigin {
  /** The card face in the hand. */
  rect: DOMRect;
  /** The full card image in the hand, if it had one. */
  imageSrc: string | null;
  /** How many cards each tile of this card held before, by group id. */
  tilesBefore: Map<string, string>;
}

/** The tiles of a card on a seat's battlefield, untapped and tapped. */
function tilesOf(seat: number, cardId: string): HTMLElement[] {
  return [
    ...document.querySelectorAll<HTMLElement>(
      `.seat[data-seat="${seat.toString()}"] .bf-tile[data-card-id="${CSS.escape(cardId)}"]:not([data-part])`,
    ),
  ];
}

/**
 * The tile a played card went to, found by what changed: a tile that was not there before, or
 * the pile that holds one more. A land can enter tapped, so the tile can be a tapped one.
 */
function landingTile(
  seat: number,
  cardId: string,
  before: Map<string, string>,
): { tile: HTMLElement; joinsPile: boolean } | null {
  const tiles = tilesOf(seat, cardId);
  const fresh = tiles.find((t) => !before.has(t.dataset.groupId ?? ''));
  if (fresh) {
    // A new group with more than the played card in it is a pile the card merged into.
    return { tile: fresh, joinsPile: BigInt(fresh.dataset.qty ?? '1') > 1n };
  }
  const grown = tiles.find((t) => {
    const was = before.get(t.dataset.groupId ?? '');
    return was !== undefined && BigInt(t.dataset.qty ?? '0') > BigInt(was);
  });
  return grown ? { tile: grown, joinsPile: true } : null;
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
    tilesBefore: new Map(
      tilesOf(seat, cardId).map((t) => [t.dataset.groupId ?? '', t.dataset.qty ?? '0']),
    ),
  };
}

/**
 * Flies a played card from where it was in the hand to its battlefield tile. The card
 * changes shape on the way and fades from the full card into the art the tile shows.
 * A card that enters tapped turns a quarter on the way, so it lands as its tile shows it.
 * A pile the card joins stays where it is the whole time. A new tile stays hidden
 * until the card lands on it, so the card never shows twice. Resolves on landing.
 */
export async function flyPlayedCard(origin: PlayOrigin, seat: number, cardId: string) {
  const landing = landingTile(seat, cardId, origin.tilesBefore);
  const face = landing?.tile.querySelector<HTMLElement>('.face');
  if (!landing || !face) {
    return;
  }
  const { tile, joinsPile } = landing;
  const tapped = tile.classList.contains('tapped');
  // A tapped face shows turned, so its box on screen is as wide as the card is tall. The card
  // flies upright to the face's own size around the same center, and turns as it goes.
  const shown = face.getBoundingClientRect();
  const to = tapped
    ? new DOMRect(
        shown.left + shown.width / 2 - face.offsetWidth / 2,
        shown.top + shown.height / 2 - face.offsetHeight / 2,
        face.offsetWidth,
        face.offsetHeight,
      )
    : shown;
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

  if (!joinsPile) {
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
      flying.animate(
        [
          { ...box(from), rotate: '0deg' },
          { ...box(to), rotate: tapped ? '90deg' : '0deg' },
        ],
        timing,
      ).finished,
      tileFace ? flyTileLayer(flying, tileFace, from, to, timing, true).finished : undefined,
      full?.animate([{ opacity: 1 }, { opacity: 1, offset: 0.3 }, { opacity: 0 }], timing).finished,
    ]);
  } finally {
    flying.remove();
    tile.style.visibility = '';
  }
}

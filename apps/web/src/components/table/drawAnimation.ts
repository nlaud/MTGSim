import type { FullView } from '../../generated/FullView';

/** How long a drawn card takes to fly from the library to the hand. */
export const DRAW_FLIGHT_MS = 380;
/** The gap between the starts of cards drawn together. */
const DRAW_STAGGER_MS = 90;
/** At most this many cards fly for one draw; a bigger draw still shows its first few. */
const MAX_FLYING_CARDS = 5;

export interface Draw {
  seat: number;
  count: number;
}

function total(groups: readonly { qty: string }[]): bigint {
  return groups.reduce((sum, group) => sum + BigInt(group.qty), 0n);
}

/**
 * The cards each seat drew between two views: its library shrank and its hand grew by
 * at least as much. A mulligan shuffles the hand back first, so it shows no net draw.
 */
export function findDraws(before: FullView, after: FullView): Draw[] {
  const draws: Draw[] = [];
  for (const player of after.players) {
    const old = before.players.find((p) => p.seat === player.seat);
    if (!old) {
      continue;
    }
    const fromLibrary = total(old.library) - total(player.library);
    const intoHand = total(player.hand) - total(old.hand);
    if (fromLibrary > 0n && intoHand >= fromLibrary) {
      const count = fromLibrary > BigInt(MAX_FLYING_CARDS) ? MAX_FLYING_CARDS : Number(fromLibrary);
      draws.push({ seat: player.seat, count });
    }
  }
  return draws;
}

/**
 * Flies drawn cards from each seat's library pile. A card drawn into the hand on screen
 * flies to its place there, face up, and the real card shows when it lands. A card drawn
 * by a seat whose hand is hidden flies face down into that seat's hand count.
 * `newKeys` lists the hand card keys each seat gained. Resolves when every card landed.
 */
export async function flyDraws(draws: Draw[], newKeys: Record<number, string[]>): Promise<void> {
  const flights: Promise<void>[] = [];
  for (const draw of draws) {
    const seatEl = document.querySelector<HTMLElement>(
      `.seat[data-seat="${draw.seat.toString()}"]`,
    );
    const pile = seatEl?.querySelector<HTMLElement>('.library-zone .pile');
    if (!pile) {
      continue;
    }
    const from = pile.getBoundingClientRect();
    const handCards = (newKeys[draw.seat] ?? [])
      .map((key) =>
        document.querySelector<HTMLElement>(`.hand [data-card-key="${CSS.escape(key)}"]`),
      )
      .filter((el): el is HTMLElement => el !== null);

    for (let i = 0; i < draw.count; i++) {
      const delay = i * DRAW_STAGGER_MS;
      const card = handCards[i];
      if (card) {
        flights.push(flyFaceUp(card, from, delay));
      } else {
        const target =
          seatEl?.querySelector<HTMLElement>('.hand-count') ??
          document.querySelector<HTMLElement>('.hand');
        if (target) {
          flights.push(flyFaceDown(from, target.getBoundingClientRect(), delay));
        }
      }
    }
  }
  await Promise.all(flights);
}

/**
 * A card that flies over the page. It hangs off the body, outside the table styles, so it
 * carries its own look: the image of the card it stands for, or a card back.
 */
function flyingCard(box: DOMRect, image: HTMLImageElement | null): HTMLElement {
  const card = document.createElement('div');
  card.className = image ? 'flying-card' : 'flying-card flying-back';
  card.setAttribute('aria-hidden', 'true');
  Object.assign(card.style, {
    left: `${box.left.toString()}px`,
    top: `${box.top.toString()}px`,
    width: `${box.width.toString()}px`,
    height: `${box.height.toString()}px`,
  });
  if (image) {
    const copy = document.createElement('img');
    copy.src = image.currentSrc || image.src;
    copy.alt = '';
    card.appendChild(copy);
  }
  document.body.appendChild(card);
  return card;
}

/** The new hand card waits hidden while a copy flies from the library into its place. */
async function flyFaceUp(card: HTMLElement, from: DOMRect, delay: number): Promise<void> {
  const face = card.querySelector<HTMLElement>('.hand-card-face') ?? card;
  const to = face.getBoundingClientRect();
  const clone = flyingCard(to, card.querySelector('img'));
  clone.style.transformOrigin = 'top left';
  card.style.visibility = 'hidden';
  const dx = from.left - to.left;
  const dy = from.top - to.top;
  try {
    await clone.animate(
      [
        {
          transform: `translate(${dx.toString()}px, ${dy.toString()}px) scale(${(from.width / to.width).toString()}, ${(from.height / to.height).toString()})`,
        },
        { transform: 'none' },
      ],
      { duration: DRAW_FLIGHT_MS, delay, easing: 'cubic-bezier(0.2, 0.7, 0.2, 1)', fill: 'both' },
    ).finished;
  } finally {
    clone.remove();
    card.style.visibility = '';
  }
}

/** A card back flies from the library into a hidden hand and fades as it arrives. */
async function flyFaceDown(from: DOMRect, to: DOMRect, delay: number) {
  const clone = flyingCard(from, null);
  const dx = to.left + to.width / 2 - (from.left + from.width / 2);
  const dy = to.top + to.height / 2 - (from.top + from.height / 2);
  try {
    await clone.animate(
      [
        { transform: 'none', opacity: 1 },
        { transform: `translate(${dx.toString()}px, ${dy.toString()}px) scale(0.35)`, opacity: 0 },
      ],
      { duration: DRAW_FLIGHT_MS, delay, easing: 'cubic-bezier(0.4, 0, 0.2, 1)', fill: 'both' },
    ).finished;
  } finally {
    clone.remove();
  }
}

/** Where each hand card shows now, by card key. */
export function measureHand(): Map<string, number> {
  const lefts = new Map<string, number>();
  for (const el of document.querySelectorAll<HTMLElement>('.hand [data-card-key]')) {
    const key = el.dataset.cardKey;
    if (key) {
      lefts.set(key, el.getBoundingClientRect().left);
    }
  }
  return lefts;
}

/**
 * Slides the hand cards that stayed from where they showed before an update to their new
 * places, so the hand opens or closes smoothly when cards arrive or leave.
 */
export function slideHand(before: Map<string, number>): void {
  for (const el of document.querySelectorAll<HTMLElement>('.hand [data-card-key]')) {
    const old = el.dataset.cardKey ? before.get(el.dataset.cardKey) : undefined;
    if (old === undefined) {
      continue;
    }
    const delta = old - el.getBoundingClientRect().left;
    if (Math.abs(delta) > 1) {
      el.animate([{ translate: `${delta.toString()}px 0` }, { translate: '0 0' }], {
        duration: DRAW_FLIGHT_MS,
        easing: 'cubic-bezier(0.2, 0.7, 0.2, 1)',
      });
    }
  }
}
